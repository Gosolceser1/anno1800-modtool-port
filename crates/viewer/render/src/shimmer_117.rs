//! Anno 117's shimmering air over hot ground (cMirage): how much of it lies on the way to each dot,
//! in a small picture, and then the scene, pushed up and down by noise. The engine runs it behind
//! the sharpening and before the bloom; which numbers it has from where:
//! docs/anno117/engine/rendering/ANNO117-EFFECT-BINDING.md, 6.1a. Both shaders are the shipped
//! text, spelled as GLSL.
//!
//! OURS: the ground around the object is flat and dry (shimmer_117.glsl), as no island is here.
//! OPEN: how the engine rounds the size of the small picture; at 3840x2160, 2560x1440 and
//! 1920x1080 it comes out whole.
use anno_files::game::Game;
use anno_files::shader_text::{HEAD, ShaderText};
use anno_files::shimmer_117::{self, EFFECT, Shimmer, Volume};

use crate::gl::*;
use crate::matrix::{Matrix, back};
use crate::measure::SCREEN;
use crate::program::Program;
use crate::scene::Value;
use crate::targets::Target;

const FUNCTIONS: &str = "data/shaders/include/functions.fxh";
const OWN: &str = include_str!("../shaders/shimmer_117.glsl");
/// The height of the ground above the sea. Any from 0.5 on, where the shader begins to see land,
/// gives the same.
const LAND: f64 = 1.0;
/// The clock begins again that often, as the numbers of a shader get coarse: this program's choice.
const HOUR: f64 = 3600.0;
const DEFINES: [&str; 5] = [
    "INTENSITY_RT_SIZE",
    "MIRAGE_DISTORTION_START_DISTANCE_WS",
    "MIRAGE_FULL_DISTORTION_DISTANCE_WS",
    "HEAT_DISTORTION_START_DISTANCE_WS",
    "HEAT_FULL_DISTORTION_DISTANCE_WS",
];
const PARTS: [&str; 6] = [
    "GetMirageDistanceMask",
    "GetHeatDistanceMask",
    "GetHeatIntensity",
    "GetMirageIntensity",
    "psCalculateIntensity",
    "psApply",
];
/// What GLSL spells differently, beyond `ShaderText`: the function that has it, there, here; one
/// after the other.
const RESPELLED: [(&str, &str, &str); 7] = [
    ("GetMirageIntensity", "cCameraBuffer[CAMERA_MAIN].", "camera_"),
    (
        "psCalculateIntensity",
        "RTMatrixInverse(cCameraBuffer[CAMERA_MAIN].MtxView)",
        "camera_MtxViewInv",
    ),
    ("psCalculateIntensity", "cCameraBuffer[CAMERA_MAIN].", "camera_"),
    ("psCalculateIntensity", "uniform bool", "bool"),
    ("psCalculateIntensity", "out_.Color = mirageMask", "out_.Color = vec4(mirageMask)"),
    ("psApply", "cCameraBuffer[CAMERA_MAIN].", "camera_"),
    ("psApply", "uniform bool", "bool"),
];
const CORNER: &str = "
VSOut corner() {
    VSOut own;
    own.Position = vec4(gl_FragCoord.x, u_into.y - gl_FragCoord.y, 0.0, 1.0);
    own.TexCoord = own.Position.xy / u_into;
    own.PosPS = gl_FragCoord.xy / u_into * 2.0 - 1.0;
    return own;
}
";
/// At the sky the game steps hundreds of times through numbers that are none, and has 0 in the end.
const MAINS: [&str; 2] = [
    "void main() {
    PSOut own;
    if (GetDepthPS(corner().Position.xy / INTENSITY_RT_SIZE) <= 0.0) { frag = vec4(0.0); return; }
    psCalculateIntensity(corner(), own, false);
    frag = own.Color;
}
",
    "void main() {
    PSOut own;
    psApply(corner(), own, false);
    frag = own.Color;
}
",
];

/// All that it takes from the game.
#[derive(Clone)]
pub struct Air {
    rules: Shimmer,
    /// Both shaders without their `main`.
    text: String,
    /// Of the province (MirageEffectIntensity).
    strength: f64,
}

impl Air {
    /// Err: what was NOT FOUND.
    pub fn read(game: &Game, strength: f64) -> Result<Self, String> {
        Ok(Self { rules: shimmer_117::read(game)?, text: text(game)?, strength })
    }
}

fn text(game: &Game) -> Result<String, String> {
    let (effect, functions) = (ShaderText::read(game, EFFECT)?, ShaderText::read(game, FUNCTIONS)?);
    let mut found = format!("{OWN}{HEAD}");
    for name in DEFINES {
        found.push_str(&effect.define(name)?);
    }
    for name in ["VSOut", "PSOut"] {
        found.push_str(&effect.structure(name)?);
    }
    found.push_str(&functions.function_giving("float", "Pow2")?);
    found.push_str(&functions.function_giving("float", "LinearStep")?);
    for name in PARTS {
        let mut own = effect.function(name)?;
        for (_, there, here) in RESPELLED.iter().filter(|one| one.0 == name) {
            if !own.contains(there) {
                return Err(format!("{there} in {name} of {EFFECT}"));
            }
            own = own.replace(there, here);
        }
        found.push('\n');
        found.push_str(&own);
    }
    Ok(found + CORNER)
}

/// The shader of the first or the second pass, for a depth with one or several samples a dot.
fn source(text: &str, which: usize, many: bool) -> String {
    text.replace("@DEPTH@", if many { "sampler2DMS" } else { "sampler2D" }) + MAINS[which]
}

/// From where and when the picture is seen that is made now.
#[derive(Clone, Copy)]
pub struct Seen {
    pub projection: Matrix,
    pub view: Matrix,
    /// How high the ground lies.
    pub ground: f64,
    /// Of the clock that all goes by which moves by itself.
    pub seconds: f64,
}

pub struct Shimmering {
    air: Air,
    /// For a depth with one sample a dot, then with several; the strength, then the scene.
    programs: [[Option<Program>; 2]; 2],
    noise: u32,
    /// Smooth between two dots and clamped (cLinearClampSampler).
    smooth: u32,
    strength: Target,
    pushed: Target,
}

impl Shimmering {
    pub fn new(air: Air) -> Self {
        let (strength, pushed) = (Target::new(R8, 1, false), Target::new(RGBA16F, 1, false));
        Self { air, programs: Default::default(), noise: 0, smooth: 0, strength, pushed }
    }

    /// Whether it is there in such a view: not when the camera looks down on the land. A view
    /// without perspective is this program's own.
    pub fn shows(&self, projection: &Matrix, view: &Matrix) -> bool {
        self.air.strength != 0.0
            && projection[11] != 0.0
            && view[6].abs() <= self.air.rules.steepest
    }

    /// The light of the *scene* through that air, one colour a dot: a texture. *frame*: what it was
    /// drawn into, for its depth. *day*: how far it is day (cDayNight.x). A vertex array has to be
    /// bound.
    pub fn run(
        &mut self,
        gl: &Gl,
        scene: u32,
        frame: &Target,
        seen: &Seen,
        day: f32,
    ) -> Result<u32, String> {
        let size = frame.size;
        let share = self.air.rules.share;
        self.strength.ready(gl, size.map(|own| ((f64::from(own) * share) as i32).max(1)), 0)?;
        self.pushed.ready(gl, size, 0)?;
        if self.noise == 0 {
            self.noise = with_depth(gl, &self.air.rules.noise);
            self.smooth = smooth(gl);
        }
        let mut settings =
            camera(seen).ok_or("shimmering air: no way back from the camera")?.to_vec();
        settings.extend([
            ("u_size", Value::Ints(2, size.to_vec())),
            ("cTimer", Value::Floats(4, vec![(seen.seconds % HOUR) as f32, 0.0, 0.0, 0.0])),
            ("cDayNight", Value::Floats(4, vec![day, 0.0, 0.0, 0.0])),
            ("cMirageIntensity", Value::Floats(1, vec![self.air.strength as f32])),
        ]);
        let units = ["cTexture0", "cTexture2", "cPostGlobalDepth", "cNoiseTex3D"];
        settings.extend((0..).zip(units).map(|(unit, name)| (name, Value::Ints(1, vec![unit]))));
        let many = usize::from(frame.samples > 0);
        for what in [BLEND, DEPTH_TEST, CULL_FACE, POLYGON_OFFSET_FILL] {
            gl.glDisable(what);
        }
        for (unit, kind, texture) in
            [(0, TEXTURE_2D, scene), (2, frame.kind(), frame.depth), (3, TEXTURE_3D, self.noise)]
        {
            gl.glActiveTexture(TEXTURE0 + unit);
            gl.glBindTexture(kind, texture);
        }
        gl.glActiveTexture(TEXTURE0 + 1);
        let mut before = 0; // the first pass must not read what it draws into
        for (which, into) in [&self.strength, &self.pushed].into_iter().enumerate() {
            let program = match &mut self.programs[many][which] {
                Some(own) => own,
                none => {
                    let own = Program::new(gl, SCREEN, &source(&self.air.text, which, many > 0));
                    none.insert(own.map_err(|why| format!("shimmering air: {why}"))?)
                }
            };
            into.begin(gl, 1);
            gl.glUseProgram(program.id);
            gl.glBindTexture(TEXTURE_2D, before);
            (0..2).for_each(|unit| gl.glBindSampler(unit, self.smooth));
            for (name, value) in &settings {
                program.set_one(gl, name, value);
            }
            program.set_one(
                gl,
                "u_into",
                &Value::Floats(2, into.size.map(|own| own as f32).to_vec()),
            );
            // SAFETY: the context is current on this thread (`Gl::load`); the array that is
            // bound has no streams, the shader makes the corners from their numbers.
            unsafe { (gl.glDrawArrays)(TRIANGLES, 0, 3) };
            (0..2).for_each(|unit| gl.glBindSampler(unit, 0));
            before = into.colors[0];
        }
        Ok(before)
    }

    pub fn forget(&mut self, gl: &Gl) {
        for program in self.programs.iter_mut().flatten().filter_map(Option::take) {
            gl.glDeleteProgram(program.id);
        }
        gl.deletes_texture(self.noise);
        gl.deletes_sampler(self.smooth);
        (self.noise, self.smooth) = (0, 0);
        self.strength.forget(gl);
        self.pushed.forget(gl);
    }
}

fn smooth(gl: &Gl) -> u32 {
    let mut own = 0;
    let edges = [WRAP_S, WRAP_T].map(|what| (what, CLAMP_TO_EDGE));
    let between = [TEXTURE_MIN_FILTER, TEXTURE_MAG_FILTER].map(|what| (what, LINEAR));
    gl.makes_sampler(&mut own);
    for (what, value) in edges.into_iter().chain(between) {
        gl.glSamplerParameteri(own, what, value);
    }
    own
}

/// The noise on the card, smooth and repeated each way (cLinearWrapSampler).
fn with_depth(gl: &Gl, own: &Volume) -> u32 {
    let mut texture = 0;
    let around = [WRAP_S, WRAP_T, WRAP_R].map(|what| (what, REPEAT));
    let last = own.levels.len() as i32 - 1;
    let between = [
        (TEXTURE_MIN_FILTER, LINEAR_MIPMAP_LINEAR),
        (TEXTURE_MAG_FILTER, LINEAR),
        (MAX_LEVEL, last),
    ];
    gl.makes_texture(&mut texture);
    gl.glActiveTexture(TEXTURE0 + 3);
    gl.glBindTexture(TEXTURE_3D, texture);
    for (level, dots) in (0..).zip(&own.levels) {
        let size = own.size.map(|one| (one >> level).max(1) as i32);
        gl.takes_deep(TEXTURE_3D, level, R8, size, (RED, UNSIGNED_BYTE), dots);
    }
    for (what, value) in around.into_iter().chain(between) {
        gl.glTexParameteri(TEXTURE_3D, what, value);
    }
    texture
}

/// The game's camera, over a ground that lies at `LAND`. It looks along +z, and its depth is
/// near / distance.
fn camera(own: &Seen) -> Option<[(&'static str, Value); 6]> {
    let Seen { projection, view, ground, .. } = own;
    let range = [projection[10] - 1.0, projection[10] + 1.0].map(|own| projection[14] / own);
    let mut turned = *view;
    for column in turned.as_chunks_mut::<4>().0 {
        column[2] = -column[2];
    }
    let mut home = back(&turned)?;
    home[13] += LAND - ground;
    let forth = [
        [1.0 / projection[0], 0.0, 0.0, 0.0],
        [0.0, 1.0 / projection[5], 0.0, 0.0],
        [0.0, 0.0, 0.0, 1.0 / range[0]],
        [0.0, 0.0, 1.0, 0.0],
    ];
    let small = |own: &[f64]| own.iter().map(|&own| own as f32).collect::<Vec<_>>();
    Some([
        ("camera_MtxProjInv", Value::Matrices4(small(forth.as_flattened()))),
        ("camera_MtxViewInv", Value::Matrices4(small(&home))),
        ("camera_CamDirection", Value::Floats(4, small(&home[8..12]))),
        ("camera_CamPosition", Value::Floats(4, small(&home[12..16]))),
        ("u_depth_range", Value::Floats(2, small(&range))),
        ("u_land", Value::Floats(1, vec![LAND as f32])),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::matrix::{look_along, moved, times};

    fn numbers(own: &[(&str, Value)], name: &str) -> Vec<f32> {
        let own = own.iter().find(|own| own.0 == name).unwrap();
        match &own.1 {
            Value::Floats(_, own) | Value::Matrices4(own) => own.clone(),
            _ => panic!("{name}"),
        }
    }

    fn seen() -> Seen {
        let (near, far) = (0.5, 200.0);
        let mut projection = [0.0; 16];
        (projection[0], projection[5], projection[11]) = (1.5, 2.5, -1.0);
        projection[10] = -(far + near) / (far - near);
        projection[14] = -2.0 * far * near / (far - near);
        // From (3, 7, 5), a little down.
        let mut away = [0.0; 16];
        (0..4).for_each(|at| away[5 * at] = 1.0);
        (away[12], away[13], away[14]) = (-3.0, -7.0, -5.0);
        let view = times(&look_along([0.6, -0.3, 0.7], [0.0, 1.0, 0.0]), &away);
        Seen { projection, view, ground: 2.0, seconds: 0.0 }
    }

    #[test]
    fn the_camera_stands_above_its_ground() {
        let own = seen();
        let told = camera(&own).unwrap();
        let place = numbers(&told, "camera_CamPosition");
        // 7 up, over a ground at 2: 5 above the land.
        for (own, wanted) in place.iter().zip([3.0, 5.0 + LAND as f32, 5.0, 1.0]) {
            assert!((own - wanted).abs() < 1e-5, "{place:?}");
        }
        let way = numbers(&told, "camera_CamDirection");
        let length = (0.6_f32 * 0.6 + 0.3 * 0.3 + 0.7 * 0.7).sqrt();
        for (own, wanted) in way.iter().zip([0.6, -0.3, 0.7]) {
            assert!((own - wanted / length).abs() < 1e-5, "{way:?}");
        }
        let range = numbers(&told, "u_depth_range");
        assert!((range[0] - 0.5).abs() < 1e-5 && (range[1] - 200.0).abs() < 1e-2, "{range:?}");
    }

    #[test]
    fn a_dot_finds_back_to_its_place() {
        let own = seen();
        let told = camera(&own).unwrap();
        let place = [6.0, 4.0, 9.5];
        let near = moved(&own.view, place);
        let [x, y, z, w] = moved(&own.projection, [near[0], near[1], near[2]]);
        let depth = 0.5 * z / w + 0.5;
        // As `GetDepthPS` makes it.
        let range =
            numbers(&told, "u_depth_range").iter().map(|&own| f64::from(own)).collect::<Vec<_>>();
        let game = 1.0 + depth * (range[0] / range[1] - 1.0);
        let through = |name: &str, at: [f64; 4]| -> [f64; 4] {
            let own = numbers(&told, name);
            std::array::from_fn(|row| {
                (0..4).map(|column| f64::from(own[4 * column + row]) * at[column]).sum()
            })
        };
        let home =
            through("camera_MtxViewInv", through("camera_MtxProjInv", [x / w, y / w, game, 1.0]));
        for (at, wanted) in
            [place[0], place[1] + LAND - own.ground, place[2]].into_iter().enumerate()
        {
            assert!((home[at] / home[3] - wanted).abs() < 1e-3, "{home:?}");
        }
    }

    /// ANNO_117: the folder of the game.
    #[test]
    #[ignore = "reads the installed game"]
    fn the_shipped_text_becomes_glsl() {
        let game = Game::open(std::env::var("ANNO_117").unwrap().as_ref()).unwrap();
        let own = text(&game).unwrap();
        for word in ["cCameraBuffer", "float4", "float3", "uniform bool", "SV_", "TEXCOORD"] {
            assert!(!own.contains(word), "{word} is left");
        }
        let all = [0, 1].map(|which| source(&own, which, true));
        assert!(all.iter().all(|own| !own.contains('@')));
        println!("{}", all[1]);
    }
}
