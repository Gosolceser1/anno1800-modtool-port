//! What water mirrors of the scene: both games look for it in the picture itself, each in its own
//! way. The water is drawn first into a small picture of its own (`u_water_mask`), then passes
//! follow the mirrored view through the depth and the colours of the scene. The twin of
//! app/gl_water_reflections.py, app/water_reflections_1800.py and app/water_reflections_117.py.
//!
//! The games look into the picture before; here it is the same one, copied before the first water.
//!
//! Anno 117 (ssr.fx): a ray by chance for four texels, then smoothed over place and over time. Its
//! last pass (csSSRBlur) is off: +0x1b6 stays 0 (0x14258406b, asked 0x142525e89). What it does
//! beyond that and we do not: a ray that finds nothing goes on over the heights of the island
//! (RaymarchTerrain), which nothing here has; polished walls mirror in the same
//! pass there, here in one of their own (`walls`).

use anno_files::mirror_rules::{MirrorRules, Size};

use crate::gl::*;
use crate::matrix::{Matrix, times};
use crate::measure::SCREEN;
use crate::program::Program;
use crate::scene::{Settings, Value};
use crate::targets::Target;
use crate::textures::Textures;

const CAMERA: &str = include_str!("../shaders/mirror_camera.glsl");
const TRACE_1800: &str = include_str!("../shaders/mirror_1800.frag");
const SMOOTH_1800: &str = include_str!("../shaders/mirror_1800_smooth.frag");
const DEPTH_117: &str = include_str!("../shaders/mirror_117_depth.glsl");
const NEAREST_117: &str = include_str!("../shaders/mirror_117_nearest.frag");
const PYRAMID_117: &str = include_str!("../shaders/mirror_117_pyramid.frag");
const TRACE_117: &str = include_str!("../shaders/mirror_117.frag");
const WALLS_117: &str = include_str!("../shaders/mirror_117_walls.frag");
const PLACE_117: &str = include_str!("../shaders/mirror_117_place.frag");
const TIME_117: &str = include_str!("../shaders/mirror_117_time.frag");
const FIRST_UNIT: u32 = 8; // the materials of the scene bind these anew
const NEAREST_LEVEL: i32 = 0x2700; // GL_NEAREST_MIPMAP_NEAREST
const BASE_LEVEL: u32 = 0x813C;

/// The scene behind the water.
#[derive(Clone, Copy)]
pub struct Seen<'a> {
    pub projection: &'a Matrix,
    /// Without the shift of a picture that is smoothed over time.
    pub straight: &'a Matrix,
    pub view: &'a Matrix,
    pub size: [i32; 2],
    /// A copy of its light, with how much is covered in the fourth number.
    pub scene: u32,
    pub depth: u32,
    /// Where the scene shows a place of the world, when it was drawn with another camera.
    pub way: Option<Matrix>,
    /// How far what moves by itself did since the picture before. 0: nobody knows.
    pub went: u32,
}

pub struct Mirror {
    rules: MirrorRules,
    mask: Target,
    result: Target,
    passes: Passes,
    array: u32,
}

enum Passes {
    Anno1800(Box<Traced>),
    Anno117(Box<Chances>),
}

/// The mirror of Anno 1800: its two programs and what they draw into.
struct Traced {
    trace: Program,
    smooth: Program,
    traced: Target,
    across: Target,
}

struct Chances {
    walls: Program,
    nearest: Program,
    further: Program,
    trace: Program,
    place: Program,
    time: Program,
    pyramid: Pyramid,
    noise: Textures,
    noise_texture: u32,
    traced: Target,
    smooth: Target,
    /// The water and what it mirrored in the picture before (cNormalRoughHistory, cReflectionHistory).
    mask_before: Target,
    before: Target,
    /// The camera of that picture.
    camera: Option<[Matrix; 2]>,
    count: i32,
}

impl Mirror {
    pub fn new(gl: &Gl, rules: MirrorRules) -> Result<Self, String> {
        let made = |source: &str| {
            let text = source.replace("//CAMERA", CAMERA).replace("//DEPTH", DEPTH_117);
            Program::new(gl, SCREEN, &rules.filled(&text))
        };
        let (format, passes) = match rules.size {
            Size::Anno1800 { factor, .. } => {
                let trace = TRACE_1800.replace("@SIZE_FACTOR@", &format!("{factor:?}"));
                let passes = Traced {
                    trace: made(&trace)?,
                    smooth: made(SMOOTH_1800)?,
                    traced: Target::new(RGBA16F, 2, false),
                    across: Target::new(RGBA16F, 1, false),
                };
                (RGBA32F, Passes::Anno1800(Box::new(passes))) // places in metres
            }
            Size::Anno117 { .. } => {
                let chance = rules.chance.as_ref().ok_or("the chances of the mirror")?;
                let mut noise = Textures::new(gl, None);
                let shipped = noise.shipped(gl, &chance.noise);
                let passes = Chances {
                    walls: made(WALLS_117)?,
                    nearest: made(NEAREST_117)?,
                    further: made(PYRAMID_117)?,
                    trace: made(TRACE_117)?,
                    place: made(PLACE_117)?,
                    time: made(TIME_117)?,
                    pyramid: Pyramid::default(),
                    noise,
                    noise_texture: shipped.ok_or("the picture of the chances of the mirror")?,
                    traced: Target::new(RGBA16F, 2, false),
                    smooth: Target::new(RGBA16F, 1, false),
                    mask_before: Target::new(RGBA16F, 1, true),
                    before: Target::new(RGBA16F, 2, false),
                    camera: None,
                    count: 0,
                };
                (RGBA16F, Passes::Anno117(Box::new(passes)))
            }
        };
        let mut array = 0;
        gl.makes_array(&mut array);
        let mask = Target::new(format, 1, true);
        let results = if rules.chance.is_some() { 2 } else { 1 };
        Ok(Self { rules, mask, result: Target::new(RGBA16F, results, false), passes, array })
    }

    /// Whether it joins what it finds in several pictures.
    pub fn is_over_time(&self) -> bool {
        matches!(self.passes, Passes::Anno117(_))
    }

    /// Draw the water into its own picture from now on, with these settings beside its own.
    pub fn begin(&mut self, gl: &Gl, size: [i32; 2]) -> Result<Settings, String> {
        let small = size.map(|own| match self.rules.size {
            Size::Anno1800 { factor, rounding, .. } => (f64::from(own) * factor + rounding) as i32,
            Size::Anno117 { halved, .. } => own >> halved,
        });
        self.turns(gl, small)?;
        gl.glDisable(BLEND);
        gl.glEnable(DEPTH_TEST);
        gl.glDepthFunc(LESS);
        gl.glDepthMask(1);
        gl.glClearColor(0.0, 0.0, 0.0, 0.0);
        gl.glClear(COLOR_BUFFER_BIT | DEPTH_BUFFER_BIT);
        let mut own = vec![("u_water_mask".into(), Value::Ints(1, vec![1]))];
        if self.is_over_time() {
            let says = self.rules.number("SAYS_ROUGH") as f32;
            own.push(("u_water_says_rough".into(), Value::Floats(1, vec![says])));
        }
        Ok(own)
    }

    /// The picture of before is what was found last, and the mask is drawn into from now on.
    fn turns(&mut self, gl: &Gl, small: [i32; 2]) -> Result<(), String> {
        if let Passes::Anno117(own) = &mut self.passes {
            std::mem::swap(&mut self.mask, &mut own.mask_before);
            std::mem::swap(&mut self.result, &mut own.before);
        }
        self.mask.ready(gl, small.map(|own| own.max(1)), 0)?;
        self.mask.begin(gl, 1);
        Ok(())
    }

    /// What the walls mirror; its texture. *drawn*: their normals, how rough they are and their
    /// depth. *scene*: the light of the picture before; it is seen with the camera of that one. *went*: `Seen::went`.
    /// None: there is no such picture yet.
    pub fn walls(
        &mut self,
        gl: &Gl,
        [normals, rough, depth]: [u32; 3],
        [projection, straight, view]: [&Matrix; 3],
        (scene, size, went): (u32, [i32; 2], u32),
    ) -> Result<Option<u32>, String> {
        let Size::Anno117 { halved, .. } = self.rules.size else { return Ok(None) };
        let small = size.map(|own| own >> halved);
        self.turns(gl, small)?;
        let Passes::Anno117(own) = &mut self.passes else { return Ok(None) };
        let before = own.camera.filter(|_| scene != 0);
        gl.glDisable(BLEND);
        gl.glDisable(CULL_FACE);
        gl.glEnable(DEPTH_TEST);
        gl.glDepthFunc(ALWAYS);
        gl.glDepthMask(1);
        gl.glBindVertexArray(self.array);
        let read = [("u_normals", normals), ("u_rough", rough), ("u_depth", depth)];
        let settings = vec![("u_downscale".into(), Value::Ints(1, vec![halved as i32]))];
        fill(gl, &mut own.walls, &read, &settings);
        gl.glDepthFunc(LESS);
        let Some([last, last_view]) = before else {
            own.camera = Some([*straight, *view]);
            self.result.forget(gl); // it says nothing of this camera
            return Ok(None);
        };
        let way = times(&last, &last_view);
        let seen = Seen { projection, straight, view, size, scene, depth, way: Some(way), went };
        self.trace(gl, &seen, 0)?;
        Ok(Some(self.result.colors[0]))
    }

    /// Follow the mirrored views. What the water has to be told then, and the texture that is in
    /// *unit* from now on. Another framebuffer is bound afterwards.
    pub fn trace(&mut self, gl: &Gl, seen: &Seen, unit: u32) -> Result<Settings, String> {
        gl.glDisable(DEPTH_TEST);
        gl.glDisable(CULL_FACE);
        gl.glDisable(BLEND);
        gl.glBindVertexArray(self.array);
        let size = self.mask.size;
        let water = self.mask.colors[0];
        let mut camera: Settings =
            vec![("u_proj".into(), matrix(seen.projection)), ("u_view".into(), matrix(seen.view))];
        let mut using = [0.0; 4];
        match &mut self.passes {
            Passes::Anno1800(own) => {
                let Traced { trace, smooth, traced, across } = &mut **own;
                let Size::Anno1800 { factor, range, .. } = self.rules.size else {
                    return Err("the rules of another game".into());
                };
                even(gl, traced, size)?; // it is read between its pixels
                across.ready(gl, size, 0)?;
                self.result.ready(gl, size, 0)?;
                traced.begin(gl, 2);
                camera.push(("u_range".into(), floats(&range)));
                let read = [("u_mask", water), ("u_depth", seen.depth), ("u_scene", seen.scene)];
                fill(gl, trace, &read, &camera);
                let blur = traced.colors[1];
                for (from, into, axis) in [
                    (traced.colors[0], &*across, [1.0, 0.0]),
                    (across.colors[0], &self.result, [0.0, 1.0]),
                ] {
                    into.begin(gl, 1);
                    let axis = vec![("u_axis".into(), floats(&axis))];
                    fill(gl, smooth, &[("u_color", from), ("u_blur", blur)], &axis);
                }
                let own = ["RIPPLE_SHIFT", "RIPPLE_POWER", "BILINEAR_FLOOR"];
                let [shift, power, floor] = own.map(|name| self.rules.number(name));
                using = [shift, power, floor, factor];
            }
            Passes::Anno117(own) => {
                let own = &mut **own;
                let Size::Anno117 {
                    halved,
                    rough_limit,
                    thickness,
                    rays,
                    varies,
                    nearest: near,
                    ..
                } = self.rules.size
                else {
                    return Err("the rules of another game".into());
                };
                own.pyramid.ready(gl, seen.size);
                for level in 0..own.pyramid.sizes.len() {
                    own.pyramid.begin(gl, level)?;
                    if level == 0 {
                        fill(gl, &mut own.nearest, &[("u_depth", seen.depth)], &camera);
                    } else {
                        // texelFetch counts from the first level that is readable: the one before.
                        let first = vec![("u_level".into(), Value::Ints(1, vec![0]))];
                        fill(gl, &mut own.further, &[("u_pyramid", own.pyramid.texture)], &first);
                    }
                }
                own.pyramid.readable(gl, 0, own.pyramid.sizes.len() - 1);
                even(gl, &mut self.result, size)?;
                own.traced.ready(gl, size, 0)?;
                own.smooth.ready(gl, size, 0)?;
                let has_before = own.before.size == size && own.mask_before.size == size;
                let before = own.camera.filter(|_| has_before);
                let changes = if before.is_some() { own.before.colors[1] } else { 0 };
                own.traced.begin(gl, 2);
                let levels = seen.size.map(|own| own.max(1).ilog2()).into_iter().max();
                let left = self.rules.number("LEVELS_LEFT");
                let highest = (f64::from(levels.unwrap_or(0)) - left).max(1.0);
                camera.extend([
                    ("u_downscale".into(), Value::Ints(1, vec![halved as i32])),
                    ("u_thickness".into(), floats(&[thickness])),
                    ("u_rough_limit".into(), floats(&[rough_limit])),
                    ("u_highest".into(), floats(&[highest])),
                    ("u_nearest".into(), floats(&[near])),
                    (
                        "u_scene_way".into(),
                        matrix(&seen.way.unwrap_or_else(|| times(seen.projection, seen.view))),
                    ),
                    ("u_count".into(), Value::Ints(1, vec![own.count])),
                    ("u_rays".into(), Value::Ints(1, vec![rays as i32])),
                    ("u_varies".into(), whether(varies && before.is_some())),
                ]);
                let read = [
                    ("u_mask", water),
                    ("u_mask_depth", self.mask.depth),
                    ("u_depth", seen.depth),
                    ("u_pyramid", own.pyramid.texture),
                    ("u_scene", seen.scene),
                    ("u_noise", own.noise_texture),
                    ("u_changes", changes),
                ];
                fill(gl, &mut own.trace, &read, &camera);
                let [mask, traced] = [("u_mask", water), ("u_traced", own.traced.colors[0])];
                let depth = ("u_mask_depth", self.mask.depth);
                own.smooth.begin(gl, 1);
                fill(gl, &mut own.place, &[mask, depth, traced], &camera);
                let last = before.unwrap_or([*seen.straight, *seen.view]);
                camera.extend([
                    ("u_has_before".into(), whether(before.is_some())),
                    ("u_proj_before".into(), matrix(&last[0])),
                    ("u_view_before".into(), matrix(&last[1])),
                    ("u_has_went".into(), whether(seen.went != 0)),
                ]);
                self.result.begin(gl, 2);
                let read = [
                    mask,
                    depth,
                    ("u_mask_before", if has_before { own.mask_before.colors[0] } else { 0 }),
                    ("u_smooth", own.smooth.colors[0]),
                    ("u_ways", own.traced.colors[1]),
                    ("u_went", seen.went),
                    ("u_before", if has_before { own.before.colors[0] } else { 0 }),
                ];
                fill(gl, &mut own.time, &read, &camera);
                own.camera = Some([*seen.straight, *seen.view]);
                own.count = own.count.wrapping_add(1);
            }
        }
        gl.glBindVertexArray(0);
        gl.glEnable(DEPTH_TEST);
        gl.glActiveTexture(TEXTURE0 + unit);
        gl.glBindTexture(TEXTURE_2D, self.result.colors[0]);
        gl.glActiveTexture(TEXTURE0);
        Ok(vec![
            ("u_water_mask".into(), Value::Ints(1, vec![0])),
            ("u_water_has_mirror".into(), Value::Ints(1, vec![1])),
            ("u_water_mirror_use".into(), floats(&using)),
        ])
    }

    pub fn forget(&mut self, gl: &Gl) {
        self.mask.forget(gl);
        self.result.forget(gl);
        let programs = match &mut self.passes {
            Passes::Anno1800(own) => {
                let Traced { trace, smooth, traced, across } = &mut **own;
                traced.forget(gl);
                across.forget(gl);
                vec![trace.id, smooth.id]
            }
            Passes::Anno117(own) => {
                own.pyramid.forget(gl);
                own.noise.forget(gl);
                for target in
                    [&mut own.traced, &mut own.smooth, &mut own.mask_before, &mut own.before]
                {
                    target.forget(gl);
                }
                let Chances { walls, nearest, further, trace, place, time, .. } = &**own;
                [walls, nearest, further, trace, place, time].map(|own| own.id).to_vec()
            }
        };
        programs.into_iter().for_each(|own| gl.glDeleteProgram(own));
        gl.deletes_array(self.array);
    }
}

/// Have the target in this *size*; its first picture is read smoothly between two pixels.
fn even(gl: &Gl, own: &mut Target, size: [i32; 2]) -> Result<(), String> {
    if own.buffer != 0 && own.size == size {
        return Ok(());
    }
    own.ready(gl, size, 0)?;
    gl.glActiveTexture(TEXTURE0);
    gl.glBindTexture(TEXTURE_2D, own.colors[0]);
    for what in [TEXTURE_MIN_FILTER, TEXTURE_MAG_FILTER] {
        gl.glTexParameteri(TEXTURE_2D, what, LINEAR);
    }
    Ok(())
}

/// Draw all pixels of what is bound.
fn fill(gl: &Gl, program: &mut Program, read: &[(&str, u32)], settings: &Settings) {
    gl.glUseProgram(program.id);
    for (unit, &(name, texture)) in (FIRST_UNIT..).zip(read) {
        gl.glActiveTexture(TEXTURE0 + unit);
        gl.glBindTexture(TEXTURE_2D, texture);
        program.set_one(gl, name, &Value::Ints(1, vec![unit as i32]));
    }
    program.set(gl, settings);
    gl.glActiveTexture(TEXTURE0);
    // SAFETY: the context is current on this thread (`Gl::load`); the array that is bound has
    // no streams, the shader makes the corners from their numbers.
    unsafe { (gl.glDrawArrays)(TRIANGLES, 0, 3) };
}

fn whether(own: bool) -> Value {
    Value::Ints(1, vec![i32::from(own)])
}

fn floats(own: &[f64]) -> Value {
    Value::Floats(own.len() as u8, own.iter().map(|&own| own as f32).collect())
}

fn matrix(own: &Matrix) -> Value {
    Value::Matrices4(own.iter().map(|&own| own as f32).collect())
}

/// The nearest depth of every 2 x 2, 4 x 4 and more pixels (cHiZBuffer).
#[derive(Default)]
struct Pyramid {
    of: [i32; 2],
    sizes: Vec<[i32; 2]>,
    texture: u32,
    buffer: u32,
}

/// The sizes below that of the picture, down to one pixel.
fn halves(size: [i32; 2]) -> Vec<[i32; 2]> {
    let half = |own: [i32; 2]| own.map(|side| (side >> 1).max(1));
    let first = half(size);
    std::iter::successors(Some(first), |own| own.iter().any(|&side| side > 1).then(|| half(*own)))
        .collect()
}

impl Pyramid {
    fn ready(&mut self, gl: &Gl, size: [i32; 2]) {
        if self.of == size {
            return;
        }
        self.forget(gl);
        (self.of, self.sizes) = (size, halves(size));
        gl.makes_frame(&mut self.buffer);
        gl.makes_texture(&mut self.texture);
        gl.glActiveTexture(TEXTURE0);
        gl.glBindTexture(TEXTURE_2D, self.texture);
        for (level, &size) in (0..).zip(&self.sizes) {
            gl.has_flat(TEXTURE_2D, level, R32F, size, RED);
        }
        gl.glTexParameteri(TEXTURE_2D, TEXTURE_MIN_FILTER, NEAREST_LEVEL);
        gl.glTexParameteri(TEXTURE_2D, TEXTURE_MAG_FILTER, NEAREST);
    }

    /// Draw into the *level*; only the one before it stays readable.
    fn begin(&self, gl: &Gl, level: usize) -> Result<(), String> {
        let before = level.saturating_sub(1);
        let [across, down] = self.sizes[level];
        let good = {
            gl.glBindFramebuffer(FRAMEBUFFER, self.buffer);
            let (what, place) = (TEXTURE_2D, COLOR_PLACE);
            gl.glFramebufferTexture2D(FRAMEBUFFER, place, what, self.texture, level as i32);
            self.readable(gl, before, before);
            gl.glViewport(0, 0, across, down);
            level > 0 || gl.glCheckFramebufferStatus(FRAMEBUFFER) == FRAMEBUFFER_COMPLETE
        };
        good.then_some(()).ok_or("the card gives no pyramid of depths".into())
    }

    fn readable(&self, gl: &Gl, first: usize, last: usize) {
        gl.glActiveTexture(TEXTURE0);
        gl.glBindTexture(TEXTURE_2D, self.texture);
        gl.glTexParameteri(TEXTURE_2D, BASE_LEVEL, first as i32);
        gl.glTexParameteri(TEXTURE_2D, MAX_LEVEL, last as i32);
    }

    fn forget(&mut self, gl: &Gl) {
        gl.deletes_frame(self.buffer);
        gl.deletes_texture(self.texture);
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pyramid_ends_with_one_pixel() {
        assert_eq!(halves([10, 3]), [[5, 1], [2, 1], [1, 1]]);
        assert_eq!(halves([1, 1]), [[1, 1]]);
    }
}
