//! Anno 117's own smooth edges at the lowest level of Anti-Aliasing (SMAA T2x): every other picture is shifted by a
//! quarter of a pixel, edges are blended, two pictures are joined, and most of what came out before stays. The passes
//! by their numbers: docs/anno117/engine/rendering/ANNO117-TAA.md, section 10.
//!
//! OURS: how much the scene covers goes along, for the empty background that the game does not have.
//! LEFT OUT: the list of edges and the pass for portraits, which change nothing here, and the smaller picture that is
//! made larger (upscaling).
mod text;

use anno_files::taa_117::TimeRules;

pub use text::sources;

use crate::gl::*;
use crate::matrix::{Matrix, back, times};
use crate::measure::SCREEN;
use crate::program::{Begun, Program};
use crate::scene::{Settings, Value};
use crate::table::More;
use crate::targets::Target;
use text::{GATHERED, PASSES};

const COMPUTE_SHADER: u32 = 0x91B9;
const WRITES: u32 = 0x88B9;
/// Before a picture is read, and before it is written again.
const BARRIER: u32 = 0x8 | 0x20 | 0x400;
const GROUP: u32 = 8;
const BACK: &str = include_str!("../../shaders/over_time_back.frag");

/// What they need of the game: the rules, and the shaders (`sources`).
pub type Needs = (TimeRules, Vec<String>);

/// Projection and view.
pub type Camera = (Matrix, Matrix);

fn format(name: &str) -> i32 {
    match name {
        "r11f_g11f_b10f" => R11F_G11F_B10F,
        "rgba8" => RGBA8,
        "r16f" => R16F,
        "rg16f" => RG16F,
        "r32f" => 0x822E,
        _ => R8,
    }
}

/// What a pass draws into, and what it reads: the names in the effect and the textures.
type Pass<'a> = (Vec<u32>, Vec<(&'a str, u32)>);

/// The *projection* with its picture *shifted*, by so much of half its width and height.
fn shifted(projection: &Matrix, [right, up]: [f64; 2]) -> Matrix {
    let mut own = *projection;
    for column in own.as_chunks_mut::<4>().0 {
        column[0] += right * column[3];
        column[1] += up * column[3];
    }
    own
}

/// Several pictures that take turns.
struct Turns<const N: usize>([Target; N]);

impl<const N: usize> Turns<N> {
    fn new(kind: i32) -> Self {
        Self(std::array::from_fn(|_| Target::new(kind, 1, false)))
    }

    /// That of so many pictures *ago*.
    fn of(&self, count: usize, ago: usize) -> u32 {
        self.0[(count + N - ago) % N].colors[0]
    }
}

pub struct OverTime {
    rules: TimeRules,
    /// The driver builds them while the first picture is made ready.
    begun: Vec<Begun>,
    programs: Vec<Program>,
    turns_back: Option<Program>,
    areas: u32,
    /// How far what moves has moved (movement.frag), as the scene lies.
    moved: Target,
    gathered: [Target; 5],
    edges: Target,
    farthest: Target,
    weights: Target,
    samples: Turns<2>,
    covers: Turns<2>,
    depths: Turns<3>,
    joined: Target,
    joined_depth: Target,
    joined_cover: Target,
    results: Turns<2>,
    result_depths: Turns<2>,
    result_covers: Turns<2>,
    /// Light and water, as the scene has them.
    done: Target,
    /// Pictures since the first.
    count: usize,
    /// The cameras of the picture before and of the one before that, without the shift.
    cameras: Option<[Camera; 2]>,
    size: [i32; 2],
    /// All pictures of that size are there.
    is_prepared: bool,
}

impl OverTime {
    pub fn new(gl: &Gl, (rules, texts): Needs) -> Self {
        let one = |kind: i32| Target::new(kind, 1, false);
        Self {
            rules,
            begun: texts.iter().map(|own| Begun::of(gl, &[(COMPUTE_SHADER, own)])).collect(),
            programs: Vec::new(),
            turns_back: None,
            areas: 0,
            moved: one(RGBA16F),
            gathered: GATHERED.map(|own| one(format(own.1))),
            edges: one(RGBA8),
            farthest: one(R16F),
            weights: one(RGBA8),
            samples: Turns::new(R11F_G11F_B10F),
            covers: Turns::new(R8),
            depths: Turns::new(R16F),
            joined: one(R11F_G11F_B10F),
            joined_depth: one(R16F),
            joined_cover: one(R16F),
            results: Turns::new(R11F_G11F_B10F),
            result_depths: Turns::new(R16F),
            result_covers: Turns::new(R16F),
            done: Target::marked(RGBA16F, false),
            count: 0,
            cameras: None,
            size: [0; 2],
            is_prepared: false,
        }
    }

    fn shift(&self, size: [i32; 2]) -> [f64; 2] {
        let own = self.rules.shifts[self.count % 2];
        std::array::from_fn(|axis| 2.0 * own[axis] / f64::from(size[axis]))
    }

    /// The projection that this picture is drawn with.
    pub fn projection(&self, projection: &Matrix, size: [i32; 2]) -> Matrix {
        if self.is_prepared(size) { shifted(projection, self.shift(size)) } else { *projection }
    }

    /// Where a place in the world is in this picture, and where it was in the one before.
    pub fn ways(&self, camera: &Camera) -> [Matrix; 2] {
        let last = self.cameras.map_or(*camera, |own| own[0]);
        [camera, &last].map(|own| times(&own.0, &own.1))
    }

    /// The picture into which the pass of the normals writes how far things moved, and the `ways`. None: this picture
    /// is not smoothed yet.
    pub fn takes(
        &mut self,
        gl: &Gl,
        size: [i32; 2],
        camera: &Camera,
    ) -> Result<Option<(u32, [Matrix; 2])>, String> {
        if !self.is_prepared(size) {
            return Ok(None);
        }
        self.moved.ready(gl, size, 0)?;
        Ok(Some((self.moved.colors[0], self.ways(camera))))
    }

    /// Let what is drawn from now on say how far it moved. *goes_on*: beside what the pass of the normals wrote.
    pub fn begin(&mut self, gl: &Gl, size: [i32; 2], goes_on: bool) -> Result<(), String> {
        self.moved.ready(gl, size, 0)?;
        self.moved.begin(gl, 1);
        if !goes_on {
            clear(gl);
        }
        Ok(())
    }

    /// What came before belongs to another picture.
    pub fn forgets_before(&mut self) {
        self.cameras = None;
    }

    /// False: not all that it needs is there yet.
    fn ready(&mut self, gl: &Gl, size: [i32; 2]) -> Result<bool, String> {
        if self.programs.is_empty() {
            let names = std::iter::once("gather").chain(PASSES.iter().map(|own| own.name()));
            let done = |(own, name): (Begun, &str)| {
                own.done(gl).map_err(|why| format!("smooth edges over time, {name}: {why}"))
            };
            let (good, bad): (Vec<_>, Vec<_>) =
                self.begun.drain(..).zip(names).map(done).partition(Result::is_ok);
            let why: Vec<String> = bad.into_iter().filter_map(Result::err).collect();
            if !why.is_empty() {
                return Err(why.join("\n"));
            }
            self.programs = good.into_iter().flatten().collect();
            let areas = crate::unpacked::pairs(&self.rules.areas);
            self.areas = table(gl, &areas.ok_or("smooth edges over time: areas2x.dds")?);
        }
        if self.size != size {
            (self.size, self.is_prepared, self.cameras) = (size, false, None);
        }
        if !self.is_prepared {
            // One each time: all at once take the card a quarter of a second (measured at 4K).
            for own in self.all() {
                if own.buffer != 0 && own.size == size {
                    continue;
                }
                own.ready(gl, size, 0)?;
                for &texture in &own.colors {
                    gl.glBindTexture(TEXTURE_2D, texture);
                    for what in [TEXTURE_MIN_FILTER, TEXTURE_MAG_FILTER] {
                        gl.glTexParameteri(TEXTURE_2D, what, LINEAR);
                    }
                }
                return Ok(false);
            }
            self.is_prepared = true;
            return Ok(false); // this picture was drawn without a shift
        }
        if self.cameras.is_none() {
            for own in self.all() {
                // A depth of 0 says that there was nothing: nobody takes anything of it.
                own.begin(gl, own.colors.len());
                clear(gl);
            }
        }
        Ok(true)
    }

    /// Whether it smooths pictures of that *size* from now on.
    pub fn is_prepared(&self, size: [i32; 2]) -> bool {
        self.is_prepared && self.size == size
    }

    /// All but `moved`, which has its numbers already.
    fn all(&mut self) -> impl Iterator<Item = &mut Target> {
        let one = [
            &mut self.edges,
            &mut self.farthest,
            &mut self.weights,
            &mut self.joined,
            &mut self.joined_depth,
            &mut self.joined_cover,
            &mut self.done,
        ];
        let two = [&mut self.samples, &mut self.results];
        let two = two.into_iter().chain([
            &mut self.covers,
            &mut self.result_depths,
            &mut self.result_covers,
        ]);
        let two = two.flat_map(|own| own.0.iter_mut());
        one.into_iter().chain(&mut self.gathered).chain(two).chain(&mut self.depths.0)
    }

    /// Smooth the scene of *frame*, that was drawn by this *camera* with `projection`, and give it back in the
    /// same way (`done`). False: it could not yet, and the scene stays as it is.
    pub fn run(
        &mut self,
        gl: &Gl,
        more: &More,
        frame: &Target,
        camera: &Camera,
    ) -> Result<bool, String> {
        if !self.ready(gl, frame.size)? {
            return Ok(false);
        }
        let shift = self.shift(frame.size);
        let drawn = shifted(&camera.0, shift);
        let to_eye = back(&drawn).ok_or("the camera shows nothing")?;
        let to_world = back(&times(&drawn, &camera.1)).ok_or("the camera shows nothing")?;
        let [now, then] = self.ways(camera).map(|own| times(&own, &to_world));
        let older = self.cameras.map_or(*camera, |own| own[1]);
        let unshifted = {
            let mut own = crate::matrix::UNTURNED;
            (own[12], own[13]) = (-shift[0], -shift[1]);
            own
        };
        // The game's eye looks along z, this one against it.
        let mut depths = times(&camera.1, &back(&older.1).ok_or("the camera stands nowhere")?);
        for at in [2, 6, 14, 8, 9, 11] {
            depths[at] = -depths[at];
        }
        let matrix = |name: &str, own: &Matrix| {
            (name.into(), Value::Matrices4(own.iter().map(|&own| own as f32).collect()))
        };
        let settings: Settings = vec![
            ("u_size".into(), Value::Ints(2, frame.size.to_vec())),
            ("cFrameCounter".into(), Value::Ints(1, vec![(self.count % 2) as i32])),
            matrix("camera_MtxJitterInv", &unshifted),
            matrix("camera_MtxDepthProjection", &depths),
            matrix("u_to_eye", &to_eye),
            matrix("u_to_now", &now),
            matrix("u_to_then", &then),
        ];
        let count = self.count;
        let [color, depth, moved, stencil, cover] = [0, 1, 2, 3, 4].map(|at| self.first(at));
        let one = |own: &Target| own.colors[0];
        let (edges, farthest, weights) =
            (one(&self.edges), one(&self.farthest), one(&self.weights));
        let samples = [0, 1].map(|ago| self.samples.of(count, ago));
        let covers = [0, 1].map(|ago| self.covers.of(count, ago));
        let depths = [0, 1, 2].map(|ago| self.depths.of(count, ago));
        let results = [0, 1].map(|ago| self.results.of(count, ago));
        let result_depths = [0, 1].map(|ago| self.result_depths.of(count, ago));
        let result_covers = [0, 1].map(|ago| self.result_covers.of(count, ago));
        let (joined, joined_depth, joined_cover) =
            (one(&self.joined), one(&self.joined_depth), one(&self.joined_cover));
        let scene =
            [("u_scene", one(frame)), ("u_depth", frame.depth), ("u_moved", one(&self.moved))];
        // By the names in the effect, in the order of `PASSES`.
        let work: [Pass; 6] = [
            (vec![color, depth, moved, stencil, cover], scene.to_vec()),
            (vec![edges, farthest], vec![("cColorBufferRO", color), ("cDepthBuffer", depth)]),
            (vec![weights], vec![("cEdgeTextureRO", edges), ("cAreaLUT", self.areas)]),
            (
                vec![samples[0], covers[0]],
                vec![
                    ("cWeightsTextureRO", weights),
                    ("cColorBufferRO", color),
                    ("cAlphaCopyRO", cover),
                ],
            ),
            (
                vec![depths[0], joined, joined_depth, joined_cover],
                vec![
                    ("cCurrSamples", samples[0]),
                    ("cLastSamples", samples[1]),
                    ("cDilatedMaxDepthRO", farthest),
                    ("cStencilBuffer", stencil),
                    ("cVelocity", moved),
                    ("cCompVSDepthRO", depths[2]),
                    ("cLastVSDepthRO", depths[1]),
                    ("u_cover_now", covers[0]),
                    ("u_cover_last", covers[1]),
                ],
            ),
            (
                vec![results[0], result_depths[0], result_covers[0]],
                vec![
                    ("cDepthBuffer", depth),
                    ("cStencilBuffer", stencil),
                    ("cVelocity", moved),
                    ("cCurrSamples", samples[0]),
                    ("cResolvedColorRO", joined),
                    ("cResolvedAlphaRO", joined_depth),
                    ("cFeedback", results[1]),
                    ("cFeedbackDepthRO", result_depths[1]),
                    ("cCurrVSDepth", depths[0]),
                    ("u_cover_now", joined_cover),
                    ("u_cover_last", result_covers[1]),
                ],
            ),
        ];
        let formats = std::iter::once(&GATHERED[..]).chain(PASSES.iter().map(|own| own.writes));
        let groups = frame.size.map(|own| (own as u32).div_ceil(GROUP));
        for ((program, (into, from)), formats) in self.programs.iter_mut().zip(&work).zip(formats) {
            gl.glUseProgram(program.id);
            program.set(gl, &settings);
            read(gl, program, from);
            for ((unit, texture), (_, name)) in (0..).zip(into).zip(formats) {
                let own = format(name) as u32;
                // SAFETY: the context is current on this thread (`Gl::load`); numbers only.
                unsafe { (more.glBindImageTexture)(unit, *texture, 0, 0, 0, WRITES, own) };
            }
            // SAFETY: the context is current on this thread (`Gl::load`); the shader reads and
            // writes pictures only.
            unsafe { (more.glDispatchCompute)(groups[0], groups[1], 1) };
            // SAFETY: the context is current on this thread (`Gl::load`).
            unsafe { (more.glMemoryBarrier)(BARRIER) };
        }
        let program = match &mut self.turns_back {
            Some(own) => own,
            none => none.insert(Program::new(gl, SCREEN, BACK)?),
        };
        self.done.begin(gl, 2);
        for what in [BLEND, DEPTH_TEST, CULL_FACE, POLYGON_OFFSET_FILL] {
            gl.glDisable(what);
        }
        gl.glUseProgram(program.id);
        program.set(gl, &settings);
        let from =
            [("u_light", results[0]), ("u_cover", result_covers[0]), ("u_glow", frame.colors[1])];
        read(gl, program, &from);
        // SAFETY: the context is current on this thread (`Gl::load`); the array that is bound
        // has no streams, the shader makes the corners from their numbers.
        unsafe { (gl.glDrawArrays)(TRIANGLES, 0, 3) };
        gl.glEnable(DEPTH_TEST);
        gl.glActiveTexture(TEXTURE0);
        self.cameras = Some([*camera, self.cameras.map_or(*camera, |own| own[0])]);
        self.count += 1;
        Ok(true)
    }

    /// What `run` has made last.
    pub fn done(&self) -> &Target {
        &self.done
    }

    fn first(&self, at: usize) -> u32 {
        self.gathered[at].colors[0]
    }

    pub fn forget(&mut self, gl: &Gl) {
        self.all().for_each(|own| own.forget(gl));
        self.moved.forget(gl);
        gl.deletes_texture(self.areas);
        self.areas = 0;
        self.begun.drain(..).for_each(|own| own.forget(gl));
        for program in self.programs.drain(..).chain(self.turns_back.take()) {
            gl.glDeleteProgram(program.id);
        }
        (self.cameras, self.is_prepared) = (None, false);
    }
}

/// Those pixels on the card, smooth between them and never repeated (cLinearClampSampler).
fn table(gl: &Gl, (across, down, pixels): &(u32, u32, Vec<u8>)) -> u32 {
    let (mut texture, size) = (0, [*across as i32, *down as i32]);
    gl.makes_texture(&mut texture);
    gl.glActiveTexture(TEXTURE0);
    gl.glBindTexture(TEXTURE_2D, texture);
    gl.takes_flat(TEXTURE_2D, 0, RGBA8, size, (RGBA, UNSIGNED_BYTE), pixels);
    for (what, value) in [
        (TEXTURE_MIN_FILTER, LINEAR),
        (TEXTURE_MAG_FILTER, LINEAR),
        (WRAP_S, CLAMP_TO_EDGE),
        (WRAP_T, CLAMP_TO_EDGE),
    ] {
        gl.glTexParameteri(TEXTURE_2D, what, value);
    }
    texture
}

fn clear(gl: &Gl) {
    gl.glClearColor(0.0, 0.0, 0.0, 0.0);
    gl.glClear(COLOR_BUFFER_BIT);
}

/// Let the *program* in use read those pictures by their names.
fn read(gl: &Gl, program: &mut Program, from: &[(&str, u32)]) {
    for (unit, (name, texture)) in from.iter().enumerate() {
        gl.glActiveTexture(TEXTURE0 + unit as u32);
        gl.glBindTexture(TEXTURE_2D, *texture);
        program.set_one(gl, name, &Value::Ints(1, vec![unit as i32]));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::matrix::{UNTURNED, moved};

    #[test]
    fn a_shift_moves_the_picture_by_that_much_at_every_distance() {
        let mut own = UNTURNED;
        (own[10], own[11], own[14], own[15]) = (-1.0, -1.0, -1.0, 0.0);
        for far in [-2.0, -50.0] {
            let [a, b] = [own, shifted(&own, [0.25, -0.5])].map(|own| moved(&own, [1.0, 2.0, far]));
            assert!((b[0] / b[3] - a[0] / a[3] - 0.25).abs() < 1e-12);
            assert!((b[1] / b[3] - a[1] / a[3] + 0.5).abs() < 1e-12);
        }
    }
}
