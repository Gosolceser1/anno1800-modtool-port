//! The shade in corners (ambient occlusion) of both games: the twin of app/gl_ambient_occlusion.py.
//!
//! The scene is drawn once for its depth and the way its surfaces look; the games' own
//! ambient_ssao.fx (`hlsl`) makes one number a pixel of that, which darkens the light of the sky.
//! Anno 1800 takes the ways of the faces, Anno 117 the normals that its light uses, with the
//! decals over them. A view without
//! perspective, which no game has, is the viewer's own: Anno 1800's shader with even depths (`level`);
//! Anno 117 has no shade there.
use anno_files::game::Which;
use anno_files::occlusion::Occlusion;

use crate::contact_shade::ContactShade;
use crate::early::Early;
use crate::gl::*;
use crate::hlsl;
use crate::matrix::Matrix;
use crate::measure::SCREEN;
use crate::program::Program;
use crate::scene::Value;
use crate::targets::Target;
use crate::versions::{DEPTH_FRAGMENT, FRAGMENT, depth_ending, ended, without};

/// Smaller pictures have no quarter.
const LEAST: i32 = 8;

/// What a step draws into, and what it reads by which name (`Picture`).
struct Step {
    into: usize,
    reads: &'static [(&'static str, Picture)],
}

#[derive(Clone, Copy)]
enum Picture {
    SceneDepth,
    Normals,
    Own(usize),
}

const DEPTH: usize = 0;
const RAW: usize = 1;
const FIRST: usize = 2;
const SECOND: usize = 3;
/// A smaller shade, made as large as the picture.
const FULL: usize = 4;

use Picture::{Normals, Own, SceneDepth};

const STEPS_117: [Step; 5] = [
    Step { into: DEPTH, reads: &[("cDepthBuffer", SceneDepth), ("cSceneNormalsBuffer", Normals)] },
    Step { into: RAW, reads: &[("cViewDepthNormalTex", Own(DEPTH))] },
    Step { into: SECOND, reads: &[("cDeInterleavedAOTex", Own(RAW))] },
    Step { into: FIRST, reads: &[("cAOTex", Own(SECOND)), ("cViewDepthNormalTex", Own(DEPTH))] },
    Step { into: SECOND, reads: &[("cAOTex", Own(FIRST)), ("cViewDepthNormalTex", Own(DEPTH))] },
];
/// `hlsl::ENLARGE`, which Anno 117 has at its lower levels of Lighting.
const ENLARGED: Step = Step {
    into: FULL,
    reads: &[
        ("cAOTex", Own(SECOND)),
        ("cViewDepthNormalTex", Own(DEPTH)),
        ("cDepthBuffer", SceneDepth),
    ],
};
const STEPS_1800: [Step; 5] = [
    Step { into: DEPTH, reads: &[("cDepthBuffer", SceneDepth)] },
    Step { into: RAW, reads: &[("cLinearDepthTex", Own(DEPTH)), ("cSceneNormalsBuffer", Normals)] },
    Step { into: SECOND, reads: &[("cQuarterSizeAO", Own(RAW)), ("cLinearDepthTex", Own(DEPTH))] },
    Step { into: FIRST, reads: &[("cAOZTex", Own(SECOND))] },
    Step { into: SECOND, reads: &[("cAOZTex", Own(FIRST))] },
];

/// The end of the scene shader, and what stands before it when it writes the normal: gbuffer.fxh
/// PackGBufferInternal, with alpha for the decals.
const SCENE_END: &str = "    if (u_linear_out == 1) {\n        frag = vec4(linear_lit, alpha);";
const NORMALS_END: &str = "    frag = vec4(wn * 0.5 + 0.5, u_mode == 2 ? alpha : 1.0);\n    water_mark = vec4(roughness, 0.0, 0.0, frag.a);\n";

/// Between these marks the scene shader works out its light. A normal does not need it, and the maps
/// that it reads (the sun's, the shade itself) are not there yet when the normals are drawn.
const LIGHT: [&str; 2] = ["    // @LIGHT@\n", "    // @LIT@\n"];

/// The scene shader, writing the normal that its light uses (Anno 117).
pub fn normals_source() -> String {
    with_way(&(NORMALS_END.to_owned() + "    went = vec4(0.0);\n"), WAY)
}

/// The same for what moved: how far it did goes out beside the normal, as `GBuffer.Dst3` of Anno 117 (gbuffer.fxh).
/// It belongs to `movement::vertex`.
pub fn moving_source() -> String {
    let own = format!("in vec3 v_then;\nuniform mat4 u_to_now;\nuniform mat4 u_to_then;\n{WAY}");
    with_way(&(NORMALS_END.to_owned() + WENT), &own)
}

fn with_way(end: &str, declared: &str) -> String {
    let own = without(&ended(&FRAGMENT.replace("\r\n", "\n"), SCENE_END, end), LIGHT);
    own.replacen(MARK, &format!("{declared}{MARK}"), 1)
}

/// The line of the scene shader before which the third picture is declared.
const MARK: &str = "layout(location = 1) out vec4 water_mark;";
const WAY: &str = "layout(location = 2) out vec4 went;\n";
/// As movement.frag has it; the last number is how far away it is.
const WENT: &str = "    vec4 now = u_to_now * vec4(v_world, 1.0);\n    \
                    vec4 then = u_to_then * vec4(v_then, 1.0);\n    \
                    went = vec4(then.xy / then.w - now.xy / now.w, 0.0, now.w);\n";

/// The depth shader, writing the way of the face (Anno 1800, model_footer.fxh psModelNormalsDepth).
pub fn faces_source() -> String {
    let before = DEPTH_FRAGMENT.split("void main() {").next().unwrap_or("");
    format!("{before}{}", include_str!("../shaders/face_normals.glsl"))
}

/// The scene shader, writing the way of the face: Anno 1800 draws its solid models once for depth and normal
/// ("Model (Z Pre-Pass)", 0x141ed5e10), and its light takes that depth.
pub fn first_faces_source() -> String {
    depth_ending(FACES_END)
}

const FACES_END: &str = "    vec3 way_of_face = cross(dFdx(v_world), dFdy(v_world));\n    \
                         frag = vec4(clamp(normalize(way_of_face) * 0.5 + 0.5, 0.0, 1.0), 1.0);\n";

/// Takes one sample of a picture that has several (true), or the only one.
fn first_sample(has_many: bool) -> String {
    let text = include_str!("../shaders/first_sample.frag");
    if has_many { text.to_owned() } else { text.replace("sampler2DMS", "sampler2D") }
}

/// Makes the picture of the shade.
pub struct CornerShade {
    pub which: Which,
    numbers: Occlusion,
    sources: Vec<String>,
    programs: Vec<Program>,
    /// The same for a view without perspective.
    level: Vec<Program>,
    scene: Target,
    /// `first_sample`, of one sample and of several.
    takes: [Option<Program>; 2],
    /// The picture that takes how far things moved, beside the normals (`OverTime::takes`); 0: none.
    ways: u32,
    pictures: [Target; 5],
    /// A drawing without corners needs an array all the same.
    array: u32,
    /// Anno 117's contact shadows, which read the same depth.
    pub contact: Option<ContactShade>,
}

impl CornerShade {
    /// *sources*: `hlsl::sources` with the `defines` of the same *numbers*.
    pub fn new(which: Which, numbers: Occlusion, sources: Vec<String>) -> Self {
        // The games' formats: constants_ssao.fxh and gbuffer.fxh of Anno 117, Anno1800.exe
        // 0x141eb0410 and 0x141e868ff.
        let (scene, own) = match which {
            Which::Anno117 => (RGB10_A2, [RGBA16F, R8, R8, R8, R8]),
            Which::Anno1800 => (R11F_G11F_B10F, [R16F, R8, RG16F, RG16F, RG16F]),
        };
        Self {
            which,
            numbers,
            sources,
            programs: Vec::new(),
            level: Vec::new(),
            // Anno 117: how rough it is beside the normal, for what it mirrors.
            scene: Target::new(scene, if which == Which::Anno117 { 2 } else { 1 }, true),
            takes: [None, None],
            ways: 0,
            pictures: own.map(|format| Target::new(format, 1, false)),
            array: 0,
            contact: None,
        }
    }

    /// Whether it has a shade for a view of that *projection*.
    pub fn knows(&self, projection: &Matrix) -> bool {
        self.which == Which::Anno1800 || !is_level(projection)
    }

    /// Draw the depth and the normals from now on. False: the picture is too small. *is_level*:
    /// without perspective. *ways*: the picture for how far things move, or 0.
    pub(crate) fn begin(
        &mut self,
        gl: &Gl,
        early: &Early,
        size: [i32; 2],
        is_level: bool,
        ways: u32,
    ) -> Result<bool, String> {
        if size.iter().any(|&own| own < LEAST) {
            return Ok(false);
        }
        let programs = if is_level { &mut self.level } else { &mut self.programs };
        if programs.is_empty() && self.numbers.is_on {
            let own = if is_level { level(&self.sources)? } else { self.sources.clone() };
            let names = hlsl::STEPS.into_iter().chain([hlsl::ENLARGE]);
            let made = own.iter().zip(names).map(|(text, name)| {
                early
                    .take(gl, [SCREEN.to_owned(), text.clone()])
                    .map_err(|error| format!("{name}: {error}"))
            });
            *programs = made.collect::<Result<_, _>>()?;
        }
        if self.array == 0 {
            gl.makes_array(&mut self.array);
        }
        self.scene.ready(gl, size, 0)?;
        let (small, is_smaller) = (self.small(size), self.is_smaller());
        for (number, own) in self.pictures.iter_mut().enumerate() {
            if number == FULL {
                if is_smaller {
                    own.ready(gl, size, 0)?;
                }
                continue;
            }
            let size = small;
            if own.size != size {
                own.ready(gl, size, 0)?;
                // The outer samples of the blur lie between two pixels.
                if number == FIRST || number == SECOND {
                    gl.glBindTexture(TEXTURE_2D, own.colors[0]);
                    for what in [TEXTURE_MIN_FILTER, TEXTURE_MAG_FILTER] {
                        gl.glTexParameteri(TEXTURE_2D, what, LINEAR);
                    }
                }
            }
        }
        self.ways = ways;
        self.goes_on(gl);
        let third = COLOR_PLACE + self.scene.colors.len() as u32;
        gl.glFramebufferTexture2D(FRAMEBUFFER, third, TEXTURE_2D, ways, 0);
        // Upwards in Anno 117: under a ground decal that fades out lies the game's terrain, which
        // is not drawn here.
        let [x, y, z] = match self.which {
            Which::Anno117 => [0.5, 1.0, 0.5],
            Which::Anno1800 => [0.0; 3],
        };
        gl.glDisable(BLEND);
        gl.glEnable(DEPTH_TEST);
        gl.glDepthFunc(LESS);
        gl.glDepthMask(1);
        gl.glClearColor(x, y, z, 0.0);
        // The alpha of 0 also says that nothing moved.
        gl.glClear(COLOR_BUFFER_BIT | DEPTH_BUFFER_BIT);
        Ok(true)
    }

    /// Copy the depth that was drawn since `begin` into *into* and draw there, until `goes_on`.
    pub(crate) fn lays(&self, gl: &Gl, into: &mut Target) -> Result<(), String> {
        into.ready(gl, self.scene.size, 0)?;
        self.scene.copy_depth(gl, into);
        into.begin(gl, 0);
        Ok(())
    }

    /// Take depth and ways of the faces from *many*, one sample of each pixel, and draw on there.
    pub(crate) fn takes(&mut self, gl: &Gl, many: &Target) -> Result<(), String> {
        self.goes_on(gl);
        let has_many = many.samples > 0;
        let program = match &mut self.takes[usize::from(has_many)] {
            Some(own) => own,
            none => none.insert(Program::new(gl, SCREEN, &first_sample(has_many))?),
        };
        gl.glUseProgram(program.id);
        for (unit, texture) in [(0, many.colors[0]), (1, many.depth)] {
            gl.glActiveTexture(TEXTURE0 + unit);
            gl.glBindTexture(many.kind(), texture);
        }
        gl.glActiveTexture(TEXTURE0);
        gl.glDisable(CULL_FACE);
        gl.glDepthFunc(ALWAYS);
        program.set_one(gl, "u_faces", &Value::Ints(1, vec![0]));
        program.set_one(gl, "u_depth", &Value::Ints(1, vec![1]));
        gl.glBindVertexArray(self.array);
        // SAFETY: the context is current on this thread (`Gl::load`); the array that is bound
        // has no streams, the shader makes the corners from their numbers.
        unsafe { (gl.glDrawArrays)(TRIANGLES, 0, 3) };
        gl.glBindVertexArray(0);
        gl.glDepthFunc(LESS);
        Ok(())
    }

    /// The depth that the shade is made of.
    pub(crate) fn scene(&self) -> &Target {
        &self.scene
    }

    pub(crate) fn goes_on(&self, gl: &Gl) {
        self.scene.begin(gl, self.scene.colors.len() + usize::from(self.ways != 0));
    }

    /// What was drawn since `begin`: the normals, how rough it is, the depth. Anno 117 alone.
    pub(crate) fn drawn(&self) -> Option<[u32; 3]> {
        let [normals, rough] = self.scene.colors[..] else { return None };
        Some([normals, rough, self.scene.depth])
    }

    /// Make the shade of what was drawn since `begin`; its texture. 0: the level of
    /// Lighting has none. *eye*: without perspective, how
    /// far the eye of an equally large view with it stands.
    pub fn end(&mut self, gl: &Gl, projection: &Matrix, view: &Matrix, eye: f64) -> u32 {
        if !self.numbers.is_on {
            return 0;
        }
        let is_level = is_level(projection);
        // The way to the plane where the depth is *end* (1 or -1), from the eye.
        let plane = |end: f64| match is_level {
            true => eye + (projection[14] + end) / projection[10],
            false => projection[14] / (projection[10] - end),
        };
        let (near, far) = (plane(1.0), plane(-1.0));
        let wide = if is_level { eye } else { 1.0 };
        let size = self.small(self.scene.size);
        let own = self.numbers.constants(
            size.map(f64::from),
            [projection[0] * wide, projection[5] * wide],
            [near, far],
        );
        let numbers = own.into_iter().map(|(name, value)| (name, floats(&value)));
        let mut settings: Vec<(&str, Value)> = numbers.collect();
        if is_level {
            settings.extend([
                ("cLinearizeDepth0", floats(&[far - near])),
                ("cLinearizeDepth1", floats(&[near])),
                (EYE, floats(&[eye])),
            ]);
        }
        let view_name = match self.which {
            Which::Anno117 => {
                let range = [self.numbers.nearest, self.numbers.farthest];
                // The far one only tells the shader where the sky begins.
                settings.push(("camera_ProjDesc", floats(&range)));
                settings.push(("u_depth_range", floats(&[near, far])));
                "camera_MtxView"
            }
            Which::Anno1800 => {
                settings.push(("cProjDesc", floats(&[near, far])));
                "cMtxView"
            }
        };
        settings.push((view_name, Value::Matrices4(turned(view).to_vec())));
        let turns = self.numbers.turns.as_flattened().to_vec();
        settings.push(("u_jitter", Value::Floats(4, turns)));
        gl.glDisable(DEPTH_TEST);
        gl.glDisable(BLEND);
        gl.glDisable(CULL_FACE);
        gl.glBindVertexArray(self.array);
        let steps = match self.which {
            Which::Anno117 => &STEPS_117,
            Which::Anno1800 => &STEPS_1800,
        };
        let is_smaller = self.is_smaller();
        let steps = steps.iter().chain(is_smaller.then_some(&ENLARGED));
        for (step, program) in
            steps.zip(if is_level { &mut self.level } else { &mut self.programs })
        {
            let into = &self.pictures[step.into];
            into.begin(gl, 1);
            gl.glUseProgram(program.id);
            for (name, value) in &settings {
                program.set_one(gl, name, value);
            }
            program.set_one(gl, "u_size", &Value::Ints(2, into.size.to_vec()));
            for (unit, (name, picture)) in step.reads.iter().enumerate() {
                let texture = match picture {
                    SceneDepth => self.scene.depth,
                    Normals => self.scene.colors[0],
                    Own(number) => self.pictures[*number].colors[0],
                };
                gl.glActiveTexture(TEXTURE0 + unit as u32);
                gl.glBindTexture(TEXTURE_2D, texture);
                program.set_one(gl, name, &Value::Ints(1, vec![unit as i32]));
            }
            // SAFETY: the context is current on this thread (`Gl::load`); the array that is bound
            // has no streams, the shader makes the corners from their numbers.
            unsafe { (gl.glDrawArrays)(TRIANGLES, 0, 3) };
        }
        gl.glBindVertexArray(0);
        gl.glActiveTexture(TEXTURE0);
        gl.glEnable(DEPTH_TEST);
        self.pictures[if is_smaller { FULL } else { SECOND }].colors[0]
    }

    fn is_smaller(&self) -> bool {
        self.numbers.shrink > 1
    }

    /// The size of the shade of a picture of that *size*: rounded up, as 0x1425f5561 has it.
    fn small(&self, size: [i32; 2]) -> [i32; 2] {
        let shrink = self.numbers.shrink.max(1) as i32;
        size.map(|own| (own - 1 + shrink) / shrink)
    }

    /// Have the driver build what the pictures will ask for, with and without perspective.
    pub(crate) fn begins(&self, gl: &Gl, early: &Early) {
        // What cannot be written without perspective is told when such a picture asks for it.
        let level = level(&self.sources).unwrap_or_default();
        let shades = self.sources.iter().chain(&level).filter(|_| self.numbers.is_on);
        for text in shades.chain(self.contact.iter().map(ContactShade::source)) {
            early.begin(gl, [SCREEN.to_owned(), text.clone()]);
        }
    }

    /// The contact shadows of what `end` was called for, and how much of them the light takes.
    pub(crate) fn contacts(
        &mut self,
        (gl, early): (&Gl, &Early),
        camera: (&Matrix, &Matrix),
        to_sun: [f32; 3],
    ) -> Result<(u32, f32), String> {
        let Some(own) = &mut self.contact else { return Ok((0, 0.0)) };
        let depth = (self.scene.depth, self.scene.size);
        Ok((own.draw((gl, early), depth, self.numbers.nearest, camera, to_sun)?, own.share()))
    }

    pub fn forget(&mut self, gl: &Gl) {
        if let Some(own) = &mut self.contact {
            own.forget(gl);
        }
        let takes = self.takes.iter_mut().filter_map(Option::take);
        for program in self.programs.drain(..).chain(self.level.drain(..)).chain(takes) {
            gl.glDeleteProgram(program.id);
        }
        self.scene.forget(gl);
        self.pictures.iter_mut().for_each(|own| own.forget(gl));
        gl.deletes_array(self.array);
        self.array = 0;
    }
}

fn is_level(projection: &Matrix) -> bool {
    projection[15] != 0.0
}

const EYE: &str = "u_eye_distance";
/// What a view without perspective spells differently: the step, the text without its spaces, and
/// the new one. A pixel's place and the radius no longer shrink with the distance, and the depth
/// is even.
const LEVEL: [(usize, &str, &str); 3] = [
    (
        0,
        "=1.0/(depth*cLinearizeDepth0+cLinearizeDepth1)",
        "= (depth * cLinearizeDepth0 + cLinearizeDepth1)",
    ),
    (1, "(cUVToView0*uv+cUVToView1)*depthVS", "(cUVToView0 * uv + cUVToView1) * u_eye_distance"),
    (1, "cRadiusToScreen/depthVS", "cRadiusToScreen / u_eye_distance"),
];

/// The *sources* of Anno 1800 for a view without perspective. Err: they are spelled otherwise.
fn level(sources: &[String]) -> Result<Vec<String>, String> {
    let mut own = sources.to_vec();
    for (step, old, new) in LEVEL {
        let text = &own[step];
        let place = one_place(text, old).ok_or(format!("the shade without perspective: {old}"))?;
        own[step] = format!("{}{new}{}", &text[..place.start], &text[place.end..]);
    }
    let text = &own[1];
    let line = format!("uniform float {EYE};");
    if !text.contains(&line) {
        let first = text.find("uniform ").ok_or("the shade without perspective: no setting")?;
        own[1] = format!("{}{line}\n{}", &text[..first], &text[first..]);
    }
    Ok(own)
}

/// Where *wanted*, written without spaces, stands in the *text*. None: nowhere, or more than once.
fn one_place(text: &str, wanted: &str) -> Option<std::ops::Range<usize>> {
    let there: Vec<(usize, char)> =
        text.char_indices().filter(|own| !own.1.is_whitespace()).collect();
    let wanted: Vec<char> = wanted.chars().collect();
    let is_it = |own: &[(usize, char)]| own.iter().map(|own| own.1).eq(wanted.iter().copied());
    let mut found = there.windows(wanted.len()).filter(|own| is_it(own));
    let (own, None) = (found.next()?, found.next()) else { return None };
    Some(own[0].0..own.last()?.0 + 1)
}

/// What the game's code defines for its shaders.
pub fn defines(numbers: &Occlusion) -> Vec<(&'static str, u32)> {
    let mut own = vec![
        ("NUM_DIRECTIONS", numbers.directions),
        ("NUM_STEPS", numbers.steps),
        ("KERNEL_RADIUS", numbers.kernel),
        ("SLICES", numbers.turns.len() as u32),
    ];
    if numbers.is_adaptive {
        own.push(("USE_ADAPTIVE_SAMPLING", 1));
    }
    // 0x1425f63ed
    if numbers.shrink > 1 {
        own.extend([(hlsl::IS_SMALLER, 1), ("SSAO_DOWNSAMPLE_FACTOR", numbers.shrink)]);
    }
    own
}

fn floats(own: &[f64]) -> Value {
    Value::Floats(own.len() as u8, own.iter().map(|&one| one as f32).collect())
}

/// How the shader turns a normal: it multiplies rows and looks along +z, OpenGL along -z.
fn turned(view: &Matrix) -> [f32; 16] {
    std::array::from_fn(|at| {
        let (column, row) = (at / 4, at % 4);
        match (row, column) {
            (0..3, 2) => -view[row * 4 + column] as f32,
            (0..3, 0..2) => view[row * 4 + column] as f32,
            _ => f32::from(u8::from(row == column)),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_level_view_is_spelled_anew() {
        let mut own = vec![String::new(); 5];
        own[0] = "float a = 1.0 / (depth * cLinearizeDepth0\n + cLinearizeDepth1);".into();
        own[1] = "uniform vec2 uv;\nx = (cUVToView0 * uv + cUVToView1) * depthVS;\n\
                  r = cRadiusToScreen / depthVS;"
            .into();
        let new = level(&own).unwrap();
        assert_eq!(new[0], "float a = (depth * cLinearizeDepth0 + cLinearizeDepth1);");
        assert_eq!(
            new[1],
            "uniform float u_eye_distance;\nuniform vec2 uv;\n\
             x = (cUVToView0 * uv + cUVToView1) * u_eye_distance;\n\
             r = cRadiusToScreen / u_eye_distance;"
        );
        let twice = own[0].repeat(2);
        own[0] = twice;
        assert!(level(&own).is_err());
    }

    #[test]
    fn the_shaders_end_where_they_did() {
        assert_eq!(FRAGMENT.replace("\r\n", "\n").matches(SCENE_END).count(), 1);
        assert!(LIGHT.iter().all(|own| FRAGMENT.replace("\r\n", "\n").matches(own).count() == 1));
        let normals = normals_source();
        assert_eq!(normals.matches(NORMALS_END).count(), 1);
        // Nothing of the light is left in `main`, neither what it reads nor what it gives.
        let (_, main) = normals.rsplit_once("void drawn() {").unwrap();
        for own in ["linear_lit", "shadow_pcf(", "game_occlusion(", "planned(", "cloud_shadow("] {
            assert!(!main.contains(own), "{own}");
        }
        assert_eq!(faces_source().matches("void main()").count(), 1);
        let first = first_faces_source();
        assert!(
            first.contains(&format!("{FACES_END}}}\n")) && !first.contains("linear_lit, alpha")
        );
        assert_eq!(first_sample(true).matches("sampler2DMS").count(), 2);
        assert_eq!(first_sample(false).matches("sampler2D ").count(), 2);
        // Both write the third picture, or the card would leave anything in it.
        for own in [normals, moving_source()] {
            assert_eq!((own.matches(WAY).count(), own.matches("    went = ").count()), (1, 1));
        }
        assert!(moving_source().contains("in vec3 v_then;"));
    }

    #[test]
    fn a_normal_is_turned_as_the_eye_sees_it() {
        // Seen from above: what looks up looks at the eye, which is -z for the shader.
        let view: Matrix = [1., 0., 0., 0., 0., 0., 1., 0., 0., -1., 0., 0., 5., 6., 7., 1.];
        let own = turned(&view);
        // Row vector times matrix = the matrix' rows in columns: v * m.
        let up = [0.0_f32, 1.0, 0.0, 0.0];
        let seen: Vec<f32> =
            (0..4).map(|column| (0..4).map(|row| up[row] * own[column * 4 + row]).sum()).collect();
        assert_eq!(seen, [0.0, 0.0, -1.0, 0.0]);
    }
}
