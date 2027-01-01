//! Draws the light that lamps leave in the air with the games' own light.fx: vsPointLight and
//! psPointLight, vsSpotLight and psSpotLight, and of Anno 1800 the lens flare. The twin of
//! app/gl_light_volumes.py. This gives them what the engine gives them: the camera, a copy of the
//! depth, the rows of the lamps and the meshes (`VolumeRules`). Light is added, the depth is asked
//! but not written, backs are left out; a flare does not ask the depth.
//!
//! Two functions have nothing to work on here: GetUndiscoveredCoverage (the unexplored part of a
//! map) and in Anno 1800 ComputeScattering (its fog).
use std::collections::HashMap;

use anno_files::game::{Game, Which};
use anno_files::shader_text::{HEAD, ShaderText};
use anno_files::volume_rules::VolumeRules;

use crate::gl::*;
use crate::matrix::{Matrix, back, times};
use crate::program::Program;
use crate::scene::{Settings, Value};
use crate::textures::Textures;

pub(crate) const EFFECT: &str = "data/shaders/fx/light.fx";
pub(crate) const FUNCTIONS: &str = "data/shaders/include/functions.fxh";
const DEFINES: &str = "data/shaders/include/defines.fxh";
const INSTANCES: usize = 48; // lamps in one call; the shader has 4 rows for each
const SHARED: &str = include_str!("../shaders/volumes.glsl");
const CAMERAS: [&str; 2] =
    [include_str!("../shaders/volumes_1800.glsl"), include_str!("../shaders/volumes_117.glsl")];
const FLARE: &str = include_str!("../shaders/volumes_flare.glsl");

/// A lamp that leaves light in the air, in the space of the view.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Glow {
    pub place: [f64; 3],
    pub reach: f64,
    /// What it leaves in the air, and what its flare takes.
    pub color: [f64; 3],
    pub flare: Option<[f64; 3]>,
    pub falloff: f64,
    pub volume: f64,
    pub is_spot: bool,
    /// Where it shines to; the outer half angle and 1 / (cosine of the inner - that of the outer).
    pub aim: [f64; 3],
    pub angle: f64,
    pub delta: f64,
    pub base_offset: f64,
    /// Of a beam; None: it has no picture.
    pub picture: Option<String>,
}

/// The programs' texts, read with the game: vertex and fragment of point, spot and flare.
#[derive(Clone, Debug)]
pub struct Texts {
    is_117: bool,
    own: Vec<[String; 2]>,
}

impl Texts {
    /// Err: the part of the shipped shader that is not there.
    pub fn read(game: &Game) -> Result<Self, String> {
        let is_117 = game.which == Which::Anno117;
        let effect = ShaderText::read(game, EFFECT)?;
        let shared = shared(game)?;
        let mut own = Vec::new();
        for (name, upper, inside, rows) in [
            ("PointLight", "POINT", "PointVolumeIntensity", 3),
            ("SpotLight", "SPOT", "SpotVolumeIntensity", 4),
        ] {
            let mut both = shared.clone();
            for part in ["VSIn", "VSOut", "PSOut"] {
                both += &effect.structure(&format!("{part}{name}"))?;
            }
            // Anno 117 has a name of its own for the squares' number.
            let each = format!(
                "#define CONSTANTS_PER_{upper}_LIGHT {rows}\n#define CONSTANTS_PER_{upper}_SPRITE {rows}\n"
            );
            let vertex = effect.function(&format!("vs{name}"))?;
            let pixel = effect.function(&format!("ps{name}"))?;
            own.push([
                format!("{both}{each}{vertex}\n{}", MESH_VERTEX.replace("@", name)),
                format!(
                    "{both}{}\n{pixel}\n{}",
                    effect.function(inside)?,
                    FRAGMENT.replace("$", &format!("VSOut{name}")).replace("@", name)
                ),
            ]);
        }
        if !is_117 {
            own.push(flare(&effect, &shared)?);
        }
        Ok(Self { is_117, own })
    }
}

/// What the shaders of this effect call, and what they ask of the camera and the scene.
pub(crate) fn shared(game: &Game) -> Result<String, String> {
    let [functions, defines] = [FUNCTIONS, DEFINES].map(|own| ShaderText::read(game, own));
    let functions = functions?;
    let mut shared = format!("#version 330 core\n{}{HEAD}", defines?.define("PI")?);
    for name in ["ToFloat3", "AbsPow", "LinearStep", "RayIntersectPlane"] {
        shared += &functions.function(name)?;
        shared.push('\n');
    }
    shared += SHARED;
    shared += CAMERAS[usize::from(game.which == Which::Anno117)];
    Ok(shared)
}

const MESH_VERTEX: &str = "layout(location = 0) in vec3 a_corner;
out VSOut@ v_lamp;
void main() {
    VSIn@ corner;
    corner.Position = a_corner;
    VSOut@ lamp;
    vs@(corner, gl_InstanceID, lamp);
    v_lamp = lamp;
    gl_Position = on_screen(lamp.PositionPS0);
}
";
const FRAGMENT: &str = "in $ v_lamp;
layout(location = 0) out vec4 frag;
void main() {
    PSOut@ light;
    ps@(v_lamp, light);
    frag = light.Color;
}
";

/// The lens flare: its geometry shader sends a strip, of which each corner takes its own here.
fn flare(effect: &ShaderText, shared: &str) -> Result<[String; 2], String> {
    let mut both = shared.to_owned();
    for part in ["VSOut", "GSOut", "PSOut"] {
        both += &effect.structure(&format!("{part}LensFlare"))?;
    }
    for name in ["PIQUARTER", "LENSFLARE_FALLOFF", "LENSFLARE_VOLUME"] {
        both += &effect.define(name)?;
    }
    // A number is a truth value there.
    let corner = effect.function("vsLensFlare")?;
    let parts: Vec<&str> = corner.split("&&").collect();
    let mut one = parts[0].to_owned();
    for own in &parts[1..] {
        one += if own.trim_start().starts_with("step(") { "*" } else { "&&" };
        one += own;
    }
    let strip =
        effect.function("gsLensFlare")?.replace("VSOutLensFlare in_", "VSOutLensFlare in_[1]");
    let pixel = wide_dots(&effect.function("psLensFlare")?);
    let (before, main) = FLARE.split_once("//MAIN").ok_or("the text of the flare")?;
    let end = FRAGMENT.replace("$", "GSOutLensFlare").replace("@", "LensFlare");
    Ok([
        format!(
            "{both}#define CONSTANTS_PER_POINT_LIGHT_LENSFLARE 3\n{one}\n{before}{strip}\n{main}"
        ),
        format!("{both}{pixel}\n{end}"),
    ])
}

/// `dot(in_.Color, 5.0)` with a vector: HLSL makes one of the number by itself.
fn wide_dots(text: &str) -> String {
    let (mut found, mut left) = (String::new(), text);
    while let Some(at) = left.find("dot(") {
        let begins = at + "dot(".len();
        let (before, rest) = left.split_at(begins);
        found += before;
        left = rest;
        let own = rest.split_once(')').and_then(|(own, behind)| {
            let (first, second) = own.split_once(',')?;
            let number: f64 = second.trim().trim_end_matches('f').parse().ok()?;
            Some((format!("{first}, vec3({number:?}))"), behind))
        });
        if let Some((own, behind)) = own {
            found += &own;
            left = behind;
        }
    }
    found + left
}

/// What is drawn once: corners in a buffer.
#[derive(Clone, Copy, Default)]
struct Shape {
    array: u32,
    buffer: u32,
    corners: i32,
}

pub struct Volumes {
    rules: VolumeRules,
    is_117: bool,
    texts: Vec<[String; 2]>,
    programs: Vec<Option<Result<Program, ()>>>,
    shapes: [Shape; 3], // square, half ball, cone
    textures: Textures,
    pictures: HashMap<String, u32>,
    black: u32,
    flares: Vec<f32>,
    /// What went wrong, to be told.
    pub missing: Vec<String>,
}

const SQUARE: usize = 0;
const BALL: usize = 1;
const CONE: usize = 2;
const POINT: usize = 0;
const SPOT: usize = 1;
const LENS: usize = 2;

impl Volumes {
    /// *read* gives the bytes of a shipped picture, of which *glows* say the names.
    pub fn new(gl: &Gl, rules: VolumeRules, texts: Texts) -> Option<Self> {
        let square = [[-1., 1.], [1., 1.], [-1., -1.], [-1., -1.], [1., 1.], [1., -1.]];
        let square = square.map(|[x, y]: [f32; 2]| [x, y, 0.0]);
        let shapes = [&square[..], &rules.sphere, &rules.cone].map(|own| shape(gl, own));
        let mut textures = Textures::new(gl, None);
        let black = textures.picture(gl, 1, 1, &[0; 4])?;
        Some(Self {
            rules,
            is_117: texts.is_117,
            programs: texts.own.iter().map(|_| None).collect(),
            texts: texts.own,
            shapes,
            textures,
            pictures: HashMap::new(),
            black,
            flares: Vec::new(),
            missing: Vec::new(),
        })
    }

    /// Put the picture with that *name* on the card; None: it cannot be read, and is black.
    pub fn takes(&mut self, gl: &Gl, name: &str, file: Option<&[u8]>) {
        let own = file.and_then(|own| {
            let texture = self.textures.shipped(gl, own)?;
            gl.glBindTexture(TEXTURE_2D, texture);
            gl.glTexParameteri(TEXTURE_2D, WRAP_S, CLAMP_TO_EDGE);
            gl.glTexParameteri(TEXTURE_2D, WRAP_T, CLAMP_TO_EDGE);
            Some(texture)
        });
        if own.is_none() {
            self.missing.push(format!("the picture of light {name}"));
        }
        self.pictures.insert(name.to_lowercase(), own.unwrap_or(self.black));
    }

    /// Add the glows and beams to the scene that is bound; *depth*: a copy of its depth. The
    /// flares wait for `flares`. Only the first picture of the target is drawn into.
    pub fn draw(
        &mut self,
        gl: &Gl,
        (projection, view): (&Matrix, &Matrix),
        height: i32,
        depth: u32,
        glows: &[Glow],
    ) {
        self.flares.clear();
        let camera = Camera::new(projection, view);
        if self.is_117 && camera.is_parallel {
            return; // its shaders only know perspective
        }
        let Some(told) = camera.settings(self.is_117) else { return };
        let scale = f64::from(height) * projection[5]; // 2 * half the height
        let (mut squares, mut balls) = (Vec::new(), Vec::new());
        let mut cones: Vec<(&str, Vec<f32>)> = Vec::new();
        for own in glows {
            let place = mirrored(own.place);
            let [r, g, b] = own.color;
            let shines = own.volume > 0.0 && own.color.iter().any(|&own| own > 0.0);
            if shines && own.is_spot {
                let name = own.picture.as_deref().unwrap_or("");
                let list = match cones.iter().position(|own| own.0 == name) {
                    Some(at) => &mut cones[at].1,
                    None => {
                        cones.push((name, Vec::new()));
                        &mut cones.last_mut().expect("it was just put there").1
                    }
                };
                let [x, y, z] = mirrored(own.aim).map(|at| -at * own.reach);
                let (outer, wide) = (own.angle.cos(), own.angle.tan() * own.reach);
                let has_picture = f64::from(u8::from(own.picture.is_some()));
                push(list, &[place[0], place[1], place[2], own.falloff, r, g, b, outer]);
                push(list, &[x, y, z, own.delta, own.volume, wide, own.base_offset, has_picture]);
            } else if shines {
                let far = distance(own.place, camera.eye).max(1e-6);
                let is_ball = 2.0 * own.reach * scale / far > self.rules.limit;
                let list = if is_ball { &mut balls } else { &mut squares };
                push(list, &[place[0], place[1], place[2], own.reach, r, g, b, own.falloff]);
                push(list, &[own.volume, 0.0, 0.0, 0.0]);
            }
            if let Some(([r, g, b], rules)) = own.flare.zip(self.rules.flares.as_ref()) {
                let wide = 2.0 * own.angle.cos().acos() / rules.pi;
                let [x, y, z] = mirrored(own.aim);
                let list = &mut self.flares;
                push(list, &[place[0], place[1], place[2], own.reach, r, g, b, 0.0]);
                push(list, &[x, y, z, 1.0 - wide.clamp(0.0, rules.most)]);
            }
        }
        if squares.is_empty() && balls.is_empty() && cones.is_empty() {
            return;
        }
        begin(gl, false);
        // The engine's order: squares, half balls, cones by their picture.
        self.lists(gl, (POINT, SQUARE), &squares, &told, (depth, None));
        self.lists(gl, (POINT, BALL), &balls, &told, (depth, None));
        for (name, list) in &cones {
            self.lists(gl, (SPOT, CONE), list, &told, (depth, Some(name)));
        }
        end(gl);
    }

    /// Whether `flares` has something to draw.
    pub fn has_flares(&self) -> bool {
        !self.flares.is_empty()
    }

    /// Add the lens flares of the last `draw`: their pass comes after that of the particles
    /// (0x141e496a0), so smoke does not cover them.
    pub fn flares(&mut self, gl: &Gl, (projection, view): (&Matrix, &Matrix), depth: u32) {
        let Some(told) = Camera::new(projection, view).settings(self.is_117) else { return };
        let picture = self.rules.flares.as_ref().map(|own| own.picture.clone());
        let list = std::mem::take(&mut self.flares);
        begin(gl, true);
        self.lists(gl, (LENS, SQUARE), &list, &told, (depth, picture.as_deref()));
        end(gl);
    }

    fn lists(
        &mut self,
        gl: &Gl,
        (kind, shape): (usize, usize),
        list: &[f32],
        told: &Settings,
        (depth, picture): (u32, Option<&str>),
    ) {
        if list.is_empty() || self.texts.len() <= kind {
            return;
        }
        let (missing, texts) = (&mut self.missing, &self.texts[kind]);
        let program = self.programs[kind].get_or_insert_with(|| {
            Program::new(gl, &texts[0], &texts[1])
                .map_err(|why| missing.push(format!("the light in the air: {why}")))
        });
        let Ok(program) = program else { return };
        let picture = picture.and_then(|own| self.pictures.get(&own.to_lowercase()));
        let own = self.shapes[shape];
        let each = if kind == SPOT { 16 } else { 12 };
        gl.glUseProgram(program.id);
        for (unit, texture) in [(0, *picture.unwrap_or(&self.black)), (1, depth)] {
            gl.glActiveTexture(TEXTURE0 + unit);
            gl.glBindTexture(TEXTURE_2D, texture);
        }
        gl.glActiveTexture(TEXTURE0);
        gl.glBindVertexArray(own.array);
        program.set(gl, told);
        program.set_one(gl, "u_picture", &Value::Ints(1, vec![0]));
        program.set_one(gl, "u_depth", &Value::Ints(1, vec![1]));
        let is_square = f32::from(u8::from(shape == SQUARE));
        program.set_one(gl, "cLightSettings", &Value::Floats(1, vec![is_square]));
        for some in list.chunks(INSTANCES * each) {
            let many = (some.len() / each) as i32;
            program.set_one(gl, "cLightConstants", &Value::Floats(4, some.to_vec()));
            if kind == LENS {
                // SAFETY: the context is current on this thread (`Gl::load`); a shape has
                // *corners* corners in its buffer, a lens none.
                unsafe { (gl.glDrawArraysInstanced)(TRIANGLE_STRIP, 0, 4, many) };
            } else {
                // SAFETY: the context is current on this thread (`Gl::load`); a shape has
                // *corners* corners in its buffer, a lens none.
                unsafe { (gl.glDrawArraysInstanced)(TRIANGLES, 0, own.corners, many) };
            }
        }
    }

    pub fn forget(&mut self, gl: &Gl) {
        self.textures.forget(gl);
        for own in self.programs.drain(..).flatten().flatten() {
            gl.glDeleteProgram(own.id);
        }
        for own in &self.shapes {
            gl.deletes_buffer(own.buffer);
            gl.deletes_array(own.array);
        }
    }
}

fn push(list: &mut Vec<f32>, own: &[f64]) {
    list.extend(own.iter().map(|&own| own as f32));
}

/// Between the space of the view and that of the game.
pub(crate) fn mirrored([x, y, z]: [f64; 3]) -> [f64; 3] {
    [-x, y, z]
}

fn distance(a: [f64; 3], b: [f64; 3]) -> f64 {
    (0..3).map(|axis| (a[axis] - b[axis]).powi(2)).sum::<f64>().sqrt()
}

pub(crate) fn begin(gl: &Gl, is_flare: bool) {
    gl.draws_into(&[COLOR_PLACE]);
    gl.glEnable(BLEND);
    // How much is covered stays as it is.
    gl.glBlendFuncSeparate(ONE, ONE, 0, ONE);
    gl.glDepthMask(0);
    gl.glDepthFunc(LESS);
    if is_flare {
        gl.glDisable(DEPTH_TEST);
        gl.glDisable(CULL_FACE);
    } else {
        gl.glEnable(DEPTH_TEST);
        gl.glEnable(CULL_FACE);
        gl.glFrontFace(CLOCKWISE);
    }
}

pub(crate) fn end(gl: &Gl) {
    gl.glDisable(CULL_FACE);
    gl.glDisable(BLEND);
    gl.glEnable(DEPTH_TEST);
    gl.glFrontFace(COUNTER_CLOCKWISE);
    gl.glDepthMask(1);
    gl.glBindVertexArray(0);
}

fn shape(gl: &Gl, corners: &[[f32; 3]]) -> Shape {
    let mut own = Shape { corners: corners.len() as i32, ..Shape::default() };
    gl.makes_array(&mut own.array);
    gl.makes_buffer(&mut own.buffer);
    gl.glBindVertexArray(own.array);
    gl.glBindBuffer(ARRAY_BUFFER, own.buffer);
    gl.fills_buffer(ARRAY_BUFFER, corners, STATIC_DRAW);
    gl.reads_floats(own.buffer, 0, 3, size_of::<[f32; 3]>(), 0);
    gl.glBindVertexArray(0);
    own
}

/// The camera as the shaders of the games see it: in the game's own space and with the clip space
/// of Direct3D.
pub(crate) struct Camera {
    eye: [f64; 3], // in the space of the view
    is_parallel: bool,
    near: f64,
    far: f64,
    forward: [f64; 3],
    view: Matrix,
    projection: Matrix,
}

impl Camera {
    pub(crate) fn new(projection: &Matrix, view: &Matrix) -> Self {
        let eye = std::array::from_fn(|axis| {
            -(0..3).map(|row| view[axis * 4 + row] * view[12 + row]).sum::<f64>()
        });
        let mut own = *view;
        own[..4].iter_mut().for_each(|at| *at = -*at);
        Self {
            eye,
            is_parallel: projection[15] != 0.0,
            near: projection[14] / (projection[10] - 1.0),
            far: projection[14] / (projection[10] + 1.0),
            forward: [view[2], -view[6], -view[10]],
            view: own,
            projection: *projection,
        }
    }

    pub(crate) fn settings(&self, is_117: bool) -> Option<Settings> {
        #[rustfmt::skip]
        let depth = [1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 0.5, 0., 0., 0., 0.5, 1.];
        #[rustfmt::skip]
        let picture = [0.5, 0., 0., 0., 0., -0.5, 0., 0., 0., 0., 1., 0., 0.5, 0.5, 0., 1.];
        let both = times(&depth, &times(&self.projection, &self.view));
        let on_picture = times(&picture, &both);
        let front = if is_117 { "cCameraBuffer[0]." } else { "c" };
        let ([x, y, z], [a, b, c]) = (mirrored(self.eye), self.forward);
        let aspect = self.projection[5] / self.projection[0];
        let floats = |name: String, own: &[f64]| {
            (name, Value::Floats(own.len() as u8, own.iter().map(|&at| at as f32).collect()))
        };
        let mut found = vec![
            floats("u_planes".into(), &[self.near, self.far]),
            floats(format!("{front}CamPosition"), &[x, y, z, 1.0]),
            floats(format!("{front}CamDirection"), &[a, b, c, 0.0]),
            floats(format!("{front}ProjDesc"), &[self.near, self.far, 0.0, aspect]),
        ];
        let matrices = if is_117 {
            // 1 near and 0 endlessly far.
            let mut endless = self.projection;
            endless[8..].copy_from_slice(&[0.0, 0.0, 0.0, -1.0, 0.0, 0.0, self.near, 0.0]);
            vec![
                ("MtxView", self.view),
                ("MtxProj", endless),
                ("MtxProjInv", back(&endless)?),
                ("MtxViewProjTex", on_picture),
            ]
        } else {
            vec![
                ("MtxViewProj", both),
                ("MtxViewProjInv", back(&both)?),
                ("MtxViewProjTex", on_picture),
            ]
        };
        found.extend(matrices.into_iter().map(|(name, own)| {
            (format!("{front}{name}"), Value::Matrices4(own.map(|at| at as f32).to_vec()))
        }));
        Some(found)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_in_a_product_becomes_a_vector() {
        let own = wide_dots("a = dot(in_.Color, 5.0) + dot(b, c);");
        assert_eq!(own, "a = dot(in_.Color, vec3(5.0)) + dot(b, c);");
    }
}
