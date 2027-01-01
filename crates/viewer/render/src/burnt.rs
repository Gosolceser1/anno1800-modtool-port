//! The holes that damage burns into the models of Anno 1800 (`anno_files::burnt_1800`), with the text of its own shader:
//! `ApplyModelDamage` and `ModelDamageClip` of functions_damage.fxh. A model without them never gets this version of the
//! scene shader (`Version::Burnt`).
//!
//! OURS: the grids that say where a model is solid stand one behind the other in one picture, with an empty cell around
//! each, where the game binds one for each model; and what is cut goes at the end of the shader, as every hole here does.
pub use anno_files::burnt_1800::Burnt as Pictures;
use anno_files::burnt_1800::{Cells, Holes, Levels};
use anno_files::game::Game;
use anno_files::shader_text::{HEAD, ShaderText};

use crate::gl::*;
use crate::usual;
use crate::wind_text::spelled;

const DAMAGE: &str = "data/shaders/include/functions_damage.fxh";
const BASICS: &str = "data/shaders/include/functions.fxh";
const MODEL: &str = "data/shaders/include/constants_model.fxh";
/// Where the text belongs in the scene shader.
pub const PLACE: &str = "@BURNT_FUNCTIONS@\n";
/// Texels of a part in `u_burnt_rows`: the way into its mesh, which holes are open, its grid, the holes.
const FIRST_SPHERE: usize = 6;
const WIDE: usize = FIRST_SPHERE + u8::BITS as usize;
const LAYERS: u32 = 0x8C1A; // GL_TEXTURE_2D_ARRAY
const SRGB_COLORS: i32 = 0x8C43; // GL_SRGB8_ALPHA8
/// OpenGL 4.3 promises that many layers.
const MOST_LAYERS: usize = 2048;

/// What the shipped text calls our names for.
const ASKS: &str = "#undef clip
#define clip(x) if ((x) < 0) g_hole = true
#define DYNAMIC_LOOP_HINT
#define rcp(x) (1.0 / (x))
#define ddx dFdx
#define ddy dFdy
#define MODEL_IMPACTION_USE_SPHERE
#define DAMAGE_VOXEL_TEX burnt_cells
#define SAMPLETEXTURE3D_LOD(picture, way, at, level) picture(at)
#define SAMPLETEXTURE3D_UPSCALED_GRAD(picture, way, at, dx, dy) \\
    textureGrad(u_burnt_noise, at, vec3(dx), vec3(dy))
#define SAMPLETEXTURE2DARRAY_UPSCALED_GRAD(picture, way, uv, layer, dx, dy) \\
    textureGrad(u_burnt_inside, vec3(uv, layer), dx, dy)
vec4 burnt_row(int at) { return texelFetch(u_burnt_rows, ivec2(at, u_burnt - 1), 0); }
vec4 GetModelDamageImpacts(int i) { return burnt_row(@FIRST@ + i); }
vec3 GetModelVoxelStartOS() { return burnt_row(4).xyz; }
float GetModelVoxelSizeOS() { return burnt_row(4).w; }
ivec3 GetModelVoxelDim() { return ivec3(burnt_row(5).xyz + 0.5); }
// Outside of its grid nothing is solid (cLinearBorderSampler).
vec4 burnt_cells(vec3 uv) {
    vec4 grid = burnt_row(5);
    vec3 at = clamp(uv * grid.xyz, vec3(-0.5), grid.xyz + 0.5) + vec3(1.0, 1.0, 1.0 + grid.w);
    return textureLod(u_burnt_cells, at / vec3(textureSize(u_burnt_cells, 0)), 0.0);
}
";
/// What calls it.
const CALLS: &str = "
vec3 burnt_place() {
    vec4 at = vec4(v_rest_at, 1.0);
    return vec3(dot(burnt_row(0), at), dot(burnt_row(1), at), dot(burnt_row(2), at));
}
vec3 burnt_way() {
    vec3 way = v_rest_way;
    return normalize(vec3(dot(burnt_row(0).xyz, way), dot(burnt_row(1).xyz, way), dot(burnt_row(2).xyz, way)));
}
void burns_through() {
    ModelDamageClip(burnt_place(), burnt_way(), int(burnt_row(3).x + 0.5), 1.0, BURNT_NOISE);
}
void burns(inout vec3 light) {
    ApplyModelDamage(light, burnt_place(), burnt_way(), int(burnt_row(3).x + 0.5), 1.0);
}
";

const SEEN: &str = "#define BURNT_NOISE true\n";
/// psShadow of model_footer.fxh: with the way to the light, and even edges.
const CAST: &str = "in vec3 v_rest_at;
in vec3 v_rest_way;
uniform int u_burnt;
uniform sampler2D u_burnt_rows;
uniform sampler3D u_burnt_cells;
uniform sampler3D u_burnt_noise;
uniform sampler2DArray u_burnt_inside;
bool g_hole = false;
#define BURNT_NOISE false
";
const CASTS: &str = "    if (u_burnt > 0 && v_rest_way != vec3(0.0)) {
        burns_through();
        if (g_hole) discard;
    }
";

/// In the vertex shaders: where the corner is in what stands, or in the mesh of what moves on joints
/// (`output.PositionOS = input.Position`), and a *way* in the scene there (VtxToCamOS, VtxToLightOS: by the
/// transposed matrix, which has the joint in it).
const RESTS: &str = "out vec3 v_rest_at;
out vec3 v_rest_way;
void burnt_rests(vec3 at, vec3 way) {
    v_rest_at = at;
    v_rest_way = vec3(dot(burnt_axis(vec3(1.0, 0.0, 0.0)), way), dot(burnt_axis(vec3(0.0, 1.0, 0.0)), way),
                      dot(burnt_axis(vec3(0.0, 0.0, 1.0)), way));
}
void main() {
";
const STANDS: &str = "vec3 burnt_axis(vec3 axis) { return turned_apart(axis); }\n";
const MOVES: &str = "vec3 burnt_axis(vec3 axis) {
    vec3 found = vec3(0.0), nowhere = vec3(0.0);
    for (int k = 0; k < 16; ++k) {
        float weight = influence(k).y;
        if (k >= 4 && weight <= 0.0) break;
        int slot = int(influence(k).x + a_shifts.x + 0.5);
        if (weight <= 0.0 || slot < 0 || slot >= u_bone_count) continue;
        found += mat3(bone(slot)) * axis * weight;
    }
    to_place(a_shifts.w, nowhere, found);
    return turned_apart(found);
}
";
/// The way to the eye, as `v_view_dir` has it.
const TO_EYE: &str = "transpose(mat3(u_view)) * (u_proj[3][3] > 0.5 ? vec3(0.0, 0.0, 1.0)
        : -(u_view * vec4(position, 1.0)).xyz)";
const TO_LIGHT: &str = "-u_light_travel";

/// That vertex shader for a model with holes.
fn resting(vertex: &str, way: &str) -> String {
    let (axis, at) = if vertex.contains("vec2 influence(int k)") {
        (MOVES, "rest")
    } else {
        (STANDS, "position - v_apart")
    };
    let vertex = vertex.replace("\r\n", "\n");
    let vertex = vertex.replacen("void main() {\n", &format!("{axis}{RESTS}"), 1);
    after(&vertex, "vec3 position = on_ground(", &format!("    burnt_rests({at}, {way});\n"))
}

/// The vertex shader of the scene for a model with holes.
pub fn seen_from(vertex: &str) -> String {
    resting(vertex, TO_EYE)
}

/// The functions of the shipped shader for the scene shader. Err: the one that is NOT FOUND.
pub fn text(game: &Game) -> Result<String, String> {
    let own = ShaderText::read(game, DAMAGE)?;
    let (basics, model) = (ShaderText::read(game, BASICS)?, ShaderText::read(game, MODEL)?);
    #[rustfmt::skip]
    let names = [
        "RayIntersectInteriorPlanes", "GetRaySphereExit", "GetCutBorderNoise", "GetCutVolumeDistance",
        "GetCutVolumeExit", "SampelModelVoxelDensity", "BlendByAlpha", "FindBacksideIntersection",
        "OnExitPosOutside", "ShadeInterior", "ApplyModelDamage", "ModelDamageClip",
    ];
    let mut found = basics.function("LinearStep")? + "\n";
    for name in names {
        found += &own.function(name)?;
        found.push('\n');
    }
    // GLSL makes no numbers of a comparison, and no vector of a number.
    let ways = [
        ("(rayDirOS > 0)", "vec3(greaterThan(rayDirOS, vec3(0.0)))", 1),
        ("dot(TexMaskU, dxy)", "dot(TexMaskU, vec3(dxy))", 2),
        ("dot(TexMaskV, dxy)", "dot(TexMaskV, vec3(dxy))", 2),
    ];
    for (from, to, many) in ways {
        if found.matches(from).count() != many {
            return Err(format!("{from} in {DAMAGE}"));
        }
        found = found.replace(from, to);
    }
    let found: Vec<String> = found.lines().map(spelled).collect();
    let most = model.define("MAX_MODEL_DAMAGE_IMPACTS")?;
    let asks = ASKS.replace("@FIRST@", &FIRST_SPHERE.to_string());
    Ok(format!("{HEAD}{most}{asks}{}{CALLS}", found.join("\n")))
}

/// One MODEL with holes.
#[derive(Clone, Debug)]
pub struct Part {
    /// From where it stands in the scene into the space of its mesh, row by row; nothing changes for what
    /// moves on joints, whose corners are in that space.
    pub into_mesh: [[f32; 4]; 3],
    pub holes: Holes,
}

pub struct Burnt {
    text: String,
    /// `u_burnt_rows`, `u_burnt_cells`, `u_burnt_noise`, `u_burnt_inside`.
    pictures: [u32; 4],
    rows: Vec<[f32; 4]>,
    is_open: bool,
}

/// The grids of *parts*, one behind the other: how wide and high, all cells, and before which layer each begins. What does
/// not fit is not in it.
fn stacked(parts: &[Part]) -> ([usize; 2], Vec<u8>, Vec<usize>) {
    let most =
        |side: usize| parts.iter().map(|own| own.holes.cells.size[side]).max().unwrap_or(0) + 2;
    let [wide, high] = [most(0), most(1)];
    let (mut all, mut begins): (Vec<u8>, Vec<usize>) = (Vec::new(), Vec::new());
    let mut known: Vec<(&Cells, usize)> = Vec::new();
    for own in parts.iter().map(|own| &own.holes.cells) {
        // Many houses of one kind have the same.
        if let Some(found) = known.iter().find(|before| before.0 == own) {
            begins.push(found.1);
            continue;
        }
        let first = all.len() / (wide * high);
        let [x, y, z] = own.size;
        if first + z + 2 > MOST_LAYERS {
            break;
        }
        all.resize(all.len() + wide * high * (z + 2), 0);
        for (at, line) in own.solid.chunks_exact(x).enumerate() {
            let (row, layer) = (at % y, at / y);
            let to = ((first + layer + 1) * high + row + 1) * wide + 1;
            all[to..to + x].copy_from_slice(line);
        }
        known.push((own, first));
        begins.push(first);
    }
    ([wide, high], all, begins)
}

/// *text* with *more* behind the first line that holds *line*, which is there.
fn after(text: &str, line: &str, more: &str) -> String {
    let at = text.find(line).map(|own| own + text[own..].find('\n').map_or(0, |end| end + 1));
    let (before, behind) = text.split_at(at.unwrap_or(0));
    format!("{before}{more}{behind}")
}

/// The shaders of the sun's map, vertex and fragment, for a model with holes of that *text*.
pub fn casting(text: &str, [vertex, fragment]: [&str; 2]) -> [String; 2] {
    let fragment = fragment.replace("\r\n", "\n");
    let fragment = fragment.replacen("void main() {", &format!("{CAST}{text}\nvoid main() {{"), 1);
    [resting(vertex, TO_LIGHT), after(&fragment, "    float seen = u_mode == 1", CASTS)]
}

/// What belongs at `PLACE` of the scene shader, of that *text*.
pub fn seen(text: &str) -> String {
    format!("{SEEN}{text}")
}

impl Burnt {
    /// The functions of the shipped shader.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Of the *parts* that the materials number from 1 (`u_burnt`). None: there is none.
    pub fn new(gl: &Gl, text: String, own: &Pictures, parts: &[Part]) -> Option<Self> {
        let ([wide, high], cells, begins) = stacked(parts);
        if begins.is_empty() {
            return None;
        }
        let mut rows = Vec::with_capacity(WIDE * parts.len());
        for (at, part) in parts.iter().enumerate() {
            let grid = &part.holes.cells;
            let [x, y, z] = grid.start;
            let size = grid.size.map(|own| own as f32);
            rows.extend(part.into_mesh);
            rows.push([0.0; 4]);
            rows.push([x, y, z, grid.wide]);
            rows.push([size[0], size[1], size[2], begins.get(at).map_or(0.0, |own| *own as f32)]);
            let spheres = part.holes.spheres.iter().copied().chain(std::iter::repeat([0.0; 4]));
            rows.extend(spheres.take(WIDE - FIRST_SPHERE));
        }
        let mut pictures = [0; 4];
        let units = Self::units();
        gl.makes_textures(&mut pictures);
        let ways = |kind: u32, ends: i32, small: i32, large: i32, levels: usize| {
            let ends = [WRAP_S, WRAP_T, WRAP_R].map(|own| (own, ends));
            let ways = [(TEXTURE_MIN_FILTER, small), (TEXTURE_MAG_FILTER, large)];
            let last = [(MAX_LEVEL, levels as i32 - 1)];
            for (what, value) in ends.into_iter().chain(ways).chain(last) {
                gl.glTexParameteri(kind, what, value);
            }
        };
        gl.glActiveTexture(TEXTURE0 + units[1]);
        gl.glBindTexture(TEXTURE_3D, pictures[1]);
        let deep = cells.len() / (wide * high);
        let size = [wide as i32, high as i32, deep as i32];
        byte_cube(gl, 0, size, &cells);
        ways(TEXTURE_3D, CLAMP_TO_EDGE, LINEAR, LINEAR, 1);
        gl.glActiveTexture(TEXTURE0 + units[2]);
        gl.glBindTexture(TEXTURE_3D, pictures[2]);
        for (level, texels) in own.noise.levels.iter().enumerate() {
            byte_cube(gl, level as i32, [side(&own.noise, level); 3], texels);
        }
        ways(TEXTURE_3D, REPEAT, LINEAR_MIPMAP_LINEAR, LINEAR, own.noise.levels.len());
        gl.glActiveTexture(TEXTURE0 + units[3]);
        gl.glBindTexture(LAYERS, pictures[3]);
        for (level, texels) in own.inside.levels.iter().enumerate() {
            let (side, layers) = (side(&own.inside, level), 2);
            let (size, form) = ([side, side, layers], (RGBA, UNSIGNED_BYTE));
            gl.takes_deep(LAYERS, level as i32, SRGB_COLORS, size, form, texels);
        }
        ways(LAYERS, REPEAT, LINEAR_MIPMAP_LINEAR, LINEAR, own.inside.levels.len());
        let mut most = 1;
        // SAFETY: the context is current on this thread (`Gl::load`); the driver writes one
        // number.
        unsafe { (gl.glGetIntegerv)(MAX_ANISOTROPY, &mut most) };
        gl.glTexParameteri(LAYERS, ANISOTROPY, most);
        let own = Self { text, pictures, rows, is_open: false };
        own.sends(gl);
        Some(own)
    }

    fn units() -> [u32; 4] {
        ["u_burnt_rows", "u_burnt_cells", "u_burnt_noise", "u_burnt_inside"]
            .map(|own| usual::unit(own).unwrap_or(0))
    }

    fn sends(&self, gl: &Gl) {
        let (wide, high) = (WIDE as i32, (self.rows.len() / WIDE) as i32);
        gl.glActiveTexture(TEXTURE0 + Self::units()[0]);
        gl.glBindTexture(TEXTURE_2D, self.pictures[0]);
        gl.takes_flat(TEXTURE_2D, 0, RGBA32F, [wide, high], (RGBA, FLOAT), &self.rows);
        gl.glTexParameteri(TEXTURE_2D, TEXTURE_MIN_FILTER, NEAREST);
        gl.glTexParameteri(TEXTURE_2D, TEXTURE_MAG_FILTER, NEAREST);
    }

    /// *open*: which holes of the part with that number are, a bit each. Whether that changed anything.
    pub fn opens(&mut self, gl: &Gl, open: impl Fn(usize) -> u32) -> bool {
        let mut is_new = false;
        self.is_open = false;
        for (at, row) in self.rows.as_chunks_mut::<WIDE>().0.iter_mut().enumerate() {
            let open = open(at) as f32;
            is_new |= row[3][0] != open;
            self.is_open |= open > 0.0;
            row[3][0] = open;
        }
        if is_new {
            self.sends(gl);
        }
        is_new
    }

    /// Other programs use the same units: before each pass.
    pub fn bind(&self, gl: &Gl) {
        let kinds = [TEXTURE_2D, TEXTURE_3D, TEXTURE_3D, LAYERS];
        for ((unit, kind), own) in Self::units().into_iter().zip(kinds).zip(self.pictures) {
            gl.glActiveTexture(TEXTURE0 + unit);
            gl.glBindTexture(kind, own);
        }
    }

    pub fn forget(&self, gl: &Gl) {
        gl.deletes_textures(&self.pictures);
    }
}

fn side(own: &Levels, level: usize) -> i32 {
    (own.side >> level).max(1) as i32
}

fn byte_cube(gl: &Gl, level: i32, size: [i32; 3], texels: &[u8]) {
    gl.takes_deep(TEXTURE_3D, level, R8, size, (RED, UNSIGNED_BYTE), texels);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sun_shines_through_a_hole() {
        use crate::versions::{DEPTH_FRAGMENT, DEPTH_VERTEX, SKINNED_DEPTH_VERTEX};
        for vertex in [DEPTH_VERTEX, SKINNED_DEPTH_VERTEX] {
            let [vertex, fragment] = casting("void burns_through() {}", [vertex, DEPTH_FRAGMENT]);
            let place = |text: &str, own: &str| text.find(own).unwrap_or_else(|| panic!("{own}"));
            let rests = place(&vertex, "    burnt_rests(");
            assert!(place(&vertex, "vec3 position = on_") < rests);
            assert!(rests < place(&vertex, "= caster_position("));
            assert!(place(&fragment, "void burns_through") < place(&fragment, "void main() {"));
            assert!(place(&fragment, "float seen") < place(&fragment, "        burns_through();"));
        }
    }

    #[test]
    fn what_moves_on_joints_is_measured_in_its_mesh() {
        use crate::versions::{SKINNED_VERTEX, VERTEX};
        for (vertex, wanted) in
            [(VERTEX, "burnt_rests(position - v_apart, t"), (SKINNED_VERTEX, "burnt_rests(rest, t")]
        {
            let own = seen_from(vertex);
            assert!(own.contains(wanted), "{wanted}");
            assert_eq!(own.matches("vec3 burnt_axis(vec3 axis) {").count(), 1);
            assert_eq!(own.matches("void main() {").count(), 1);
        }
    }

    #[test]
    fn the_same_grid_is_kept_once_with_nothing_around_it() {
        let part = |size: [usize; 3]| Part {
            into_mesh: [[0.0; 4]; 3],
            holes: Holes {
                spheres: Vec::new(),
                cells: Cells {
                    size,
                    start: [0.0; 3],
                    wide: 1.0,
                    solid: vec![9; size.iter().product()],
                },
            },
        };
        let ([wide, high], all, begins) =
            stacked(&[part([2, 1, 1]), part([1, 2, 2]), part([2, 1, 1])]);
        assert_eq!(([wide, high], &begins[..], all.len()), ([4, 4], &[0, 3, 0][..], 4 * 4 * 7));
        let at = |x: usize, y: usize, z: usize| all[(z * high + y) * wide + x];
        assert_eq!(
            [at(1, 1, 1), at(2, 1, 1), at(3, 1, 1), at(1, 2, 1), at(1, 1, 0), at(1, 1, 2)],
            [9, 9, 0, 0, 0, 0]
        );
        assert_eq!(
            [at(1, 1, 4), at(1, 2, 4), at(1, 2, 5), at(2, 1, 4), at(1, 1, 6)],
            [9, 9, 9, 0, 0]
        );
    }

    #[test]
    #[ignore = "needs the installed game: ANNO_1800"]
    fn the_shipped_shader_burns_holes() {
        let game = Game::open(std::env::var_os("ANNO_1800").unwrap().as_ref()).unwrap();
        let own = text(&game).unwrap();
        for name in ["ShadeInterior", "ApplyModelDamage", "ModelDamageClip"] {
            assert!(own.contains(&format!("void {name}(")), "{name}");
        }
        assert!(
            own.contains("#define MAX_MODEL_DAMAGE_IMPACTS 8") && !own.contains("float3"),
            "{own}"
        );
    }
}
