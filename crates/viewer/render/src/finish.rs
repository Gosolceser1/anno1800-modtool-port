//! The light of the finished scene becomes the colours of the screen, once for the whole
//! picture: the twin of app/gl_hdr.py, with the smooth edges of app/gl_antialias.py.
//!
//! As in Anno 1800 every sample of a pixel is tone mapped before they are averaged.
//!
//! In a game's light its own steps join (`Finish::take`): Anno 117 sharpens the averaged light,
//! lets the air over hot ground shimmer, adds its bloom and changes the colours before the tone map;
//! Anno 1800 adds its bloom before and changes them after it.
//!
//! Particles go into the scene alone, as in both games (one colour, SV_Target 0).
use std::sync::Arc;

use anno_files::color_table::ColorTable;
use anno_files::eye_117;
use anno_files::shadow_parts::Noise;
use anno_files::sharpen_117::Sharpen;

use crate::bloom::{self, Bloom, Lit, Made, Steps};
use crate::curves::{self, Curves};
use crate::eye::Eye;
use crate::gl::*;
use crate::grade::{self, Grade};
use crate::ground::{self, Floor};
use crate::light::{Light, Model};
use crate::matrix::Matrix;
use crate::measure::SCREEN;
use crate::over_time::{Camera, OverTime};
use crate::program::Program;
use crate::scene::{Settings, Value};
use crate::sharpen::Sharpening;
use crate::shimmer_117::{self, Shimmering};
use crate::sun_flare::{Flare, Flares};
use crate::table::More;
use crate::targets::Target;
use crate::textures::Textures;

pub const FRAGMENT: &str = include_str!("../shaders/finish.frag");
const AVERAGES: usize = 3;
const PROGRAMS: usize = 5;
/// How many samples a pixel may have, the smoothest first: a choice of this program.
const SMOOTH: [i32; 3] = [8, 4, 2];
/// A unit for each picture, also for those that are never there: two kinds in one unit, and the
/// card draws nothing.
const UNITS: [(&str, i32); 7] = [
    ("u_scene", 0),
    ("u_glow", 1),
    ("u_depth", 2),
    ("u_bloom_first", bloom::UNIT),
    ("u_bloom_second", bloom::UNIT + 1),
    ("u_bloom_dirt", bloom::UNIT + 2),
    ("u_noise", bloom::UNIT + 3),
];

/// What a game does with its finished light; what was not found stays away.
pub struct Extras<'a> {
    /// The game that these are of: they are used in its light alone.
    pub model: Model,
    /// None: they were not found, and its light is shown as that of the studio.
    pub curves: Option<Curves>,
    pub table: Option<&'a ColorTable>,
    pub bloom: Option<Bloom>,
    /// The file of `bloom_117::LENS_DIRT`.
    pub dirt: Option<&'a [u8]>,
    pub sharpen: Option<Sharpen>,
    /// The shimmering air of Anno 117; none at night, as in the game.
    pub air: Option<shimmer_117::Air>,
    /// The flare of the sun of Anno 1800, which comes by day.
    pub flare: Option<Arc<Flare>>,
    /// Only for an hour of the day: the light without one is left as it is.
    pub eye: Option<eye_117::Eye>,
}

/// The same on the card.
struct Taken {
    model: Model,
    grade: Option<Grade>,
    bloom: Option<Bloom>,
    dirt: Option<u32>,
    textures: Textures,
    sharpening: Option<Sharpening>,
    shimmering: Option<Shimmering>,
    flares: Option<Flares>,
    eye: Option<Eye>,
    /// How far the eye brightens the picture.
    bright: f64,
}

impl Taken {
    fn forget(&mut self, gl: &Gl) {
        if let Some(own) = self.grade.take() {
            own.forget(gl);
        }
        if let Some(mut own) = self.sharpening.take() {
            own.forget(gl);
        }
        if let Some(mut own) = self.shimmering.take() {
            own.forget(gl);
        }
        if let Some(mut own) = self.flares.take() {
            own.forget(gl);
        }
        if let Some(mut own) = self.eye.take() {
            own.forget(gl);
        }
        self.textures.forget(gl);
    }
}

pub struct Finish {
    /// The light of the scene, and what glows over it.
    frame: Target,
    /// The colours of each sample, and then of each pixel.
    shown: Target,
    averaged: Target,
    /// The averaged light, for steps that take one a pixel.
    linear: Target,
    /// What was drawn up to a moment, for what shows something behind itself.
    copied: Target,
    /// The finished light of the picture before (cLastFrameColor).
    last: Target,
    /// `source` says which.
    programs: [Option<Program>; PROGRAMS],
    /// Of the game whose light was taken last; the programs have them in their text.
    curves: Option<Curves>,
    taken: Option<Taken>,
    /// How far the eye brightened the picture in the light before, and the share of the way from there.
    /// The viewer's own: its plain day has no eye, the hours of the clock have one.
    before: (f64, f64),
    steps: Steps,
    /// Smooths the edges over several pictures, in the place of more samples; None: this game or
    /// this level does not.
    pub over_time: Option<OverTime>,
    /// It did, for the picture that is made now.
    is_smoothed: bool,
    /// From where and when this picture is seen; None: the air never shimmers. Before `end` or `colors`.
    pub seen: Option<shimmer_117::Seen>,
    /// The noise against steps of colour, how strong it is, and the game that it is of.
    noise: Option<(u32, f32, Model)>,
    /// A drawing without corners of its own needs one.
    array: u32,
}

/// The samples of a pixel that the card can do, the most first.
pub fn samples(gl: &Gl) -> impl Iterator<Item = i32> {
    let mut most = 0;
    // SAFETY: the context is current on this thread (`Gl::load`); the driver writes one number.
    unsafe { (gl.glGetIntegerv)(MAX_SAMPLES, &mut most) };
    SMOOTH.into_iter().filter(move |&own| own <= most)
}

impl Finish {
    pub fn new(gl: &Gl) -> Self {
        let mut array = 0;
        gl.makes_array(&mut array);
        Self {
            frame: Target::marked(RGBA16F, true),
            shown: Target::new(RGBA8, 1, true),
            averaged: Target::new(RGBA8, 1, false),
            linear: Target::marked(RGBA16F, false),
            copied: Target::new(RGBA16F, 1, true),
            last: Target::new(RGBA16F, 1, false),
            programs: [const { None }; PROGRAMS],
            curves: None,
            taken: None,
            before: (1.0, 1.0),
            steps: Steps::default(),
            over_time: None,
            is_smoothed: false,
            seen: None,
            noise: None,
            array,
        }
    }

    /// Use the *noise* of the game *model* from now on, so much of it.
    pub fn take_noise(&mut self, gl: &Gl, noise: &Noise, strength: f32, model: Model) {
        let mut texture = self.noise.map_or(0, |own| own.0);
        if texture == 0 {
            gl.makes_texture(&mut texture);
        }
        gl.glActiveTexture(TEXTURE0);
        gl.glBindTexture(TEXTURE_2D, texture);
        gl.takes_flat(TEXTURE_2D, 0, R8, noise.size, (RED, UNSIGNED_BYTE), &noise.texels);
        for what in [TEXTURE_MIN_FILTER, TEXTURE_MAG_FILTER] {
            gl.glTexParameteri(TEXTURE_2D, what, NEAREST);
        }
        self.noise = Some((texture, strength, model));
    }

    /// Those of another game: the programs are built anew with them.
    pub fn take_curves(&mut self, gl: &Gl, curves: Option<Curves>) {
        if self.curves != curves {
            self.steps.forget(gl);
            self.steps.curves = curves.clone();
            self.curves = curves;
            self.forget_programs(gl);
        }
    }

    /// Use these from now on; None: none. Before `begin`.
    pub fn take(&mut self, gl: &Gl, extras: Option<Extras>) {
        self.before = (1.0, 1.0);
        if let Some(mut before) = self.taken.take() {
            self.before.0 = before.bright;
            before.forget(gl);
        }
        if let Some(own) = &extras {
            self.take_curves(gl, own.curves.clone());
        }
        self.taken = extras.map(|own| {
            let mut textures = Textures::default();
            Taken {
                model: own.model,
                grade: own.table.map(|table| Grade::new(gl, table)),
                bloom: own.bloom,
                dirt: own.dirt.and_then(|file| textures.shipped(gl, file)),
                textures,
                sharpening: own.sharpen.map(|sharpen| Sharpening::new(sharpen, own.curves)),
                shimmering: own.air.map(Shimmering::new),
                flares: own.flare.map(Flares::new),
                eye: own.eye.map(Eye::new),
                bright: 1.0,
            }
        });
    }

    /// The light is on its way to that of the last `take`, by such a *share*, with this *table*; without one it has its own.
    pub fn goes(&mut self, gl: &Gl, share: f64, table: Option<&ColorTable>) {
        self.before.1 = share;
        let grade = self.taken.as_mut().and_then(|own| own.grade.as_mut());
        if let Some((grade, table)) = grade.zip(table) {
            grade.changes(gl, table);
        }
    }

    /// Whether the air shimmers or the sun's flare trembles in such a view of the scene in that
    /// *light*, so that no picture is like the one before.
    pub fn shimmers(&self, light: &Light, projection: &Matrix, view: &Matrix) -> bool {
        let model = light.game.as_ref().map(|own| own.model);
        let own = self.taken.as_ref().filter(|own| model == Some(own.model));
        let air = own.and_then(|own| own.shimmering.as_ref());
        air.is_some_and(|own| own.shows(projection, view)) || self.flares(light, (projection, view))
    }

    /// Whether the sun leaves a flare in that view.
    pub fn flares(&self, light: &Light, (projection, view): (&Matrix, &Matrix)) -> bool {
        let model = light.game.as_ref().map(|own| own.model);
        let own = self.taken.as_ref().filter(|own| model == Some(own.model));
        let own = own.and_then(|own| own.flares.as_ref());
        own.is_some_and(|own| own.shows(light, projection, view))
    }

    /// Add it to the scene; *seconds*: the clock. Its pass comes after that of the particles.
    pub fn flare(
        &mut self,
        gl: &Gl,
        light: &Light,
        camera: (&Matrix, &Matrix),
        seconds: f64,
    ) -> Result<(), String> {
        let depth = self.copy_depth(gl)?;
        self.resume(gl);
        let own = self.taken.as_mut().and_then(|own| own.flares.as_mut());
        let done = own.map_or(Ok(()), |own| own.draw(gl, light, camera, depth, seconds));
        self.resume(gl);
        done
    }

    /// Draw the scene into light from now on (`light::settings` with *linear*), with nothing in
    /// it yet. *samples*: one of `samples`, or 0 for edges with steps.
    pub fn begin(&mut self, gl: &Gl, size: [i32; 2], samples: i32) -> Result<(), String> {
        self.is_smoothed = false;
        let which = if samples > 0 { AVERAGES + 1 } else { 0 };
        ready(gl, &mut self.programs, self.curves.as_ref(), which)?;
        self.frame.ready(gl, size, samples)?;
        self.frame.begin(gl, 2);
        gl.glDepthMask(1);
        gl.glClearColor(0.0, 0.0, 0.0, 0.0);
        gl.glClear(COLOR_BUFFER_BIT | DEPTH_BUFFER_BIT);
        self.resume(gl);
        Ok(())
    }

    /// Where the scene is drawn: a framebuffer.
    pub fn scene(&self) -> u32 {
        self.frame.buffer
    }

    /// Go on with the scene, after something was drawn elsewhere.
    pub fn resume(&self, gl: &Gl) {
        // The sharpening asks for the water, which the scene marks in the second picture.
        let marks = self.taken.as_ref().is_some_and(|own| own.sharpening.is_some());
        self.frame.begin(gl, if marks { 2 } else { 1 });
    }

    /// The scene as it is drawn so far, with one sample a pixel: a texture of its light, read
    /// smoothly between two pixels.
    pub fn copy_scene(&mut self, gl: &Gl) -> Result<u32, String> {
        self.ready_to_copy(gl)?;
        self.frame.copy(gl, self.copied.buffer);
        self.resume(gl);
        Ok(self.copied.colors[0])
    }

    /// The same of its depth.
    pub fn copy_depth(&mut self, gl: &Gl) -> Result<u32, String> {
        self.ready_to_copy(gl)?;
        self.frame.copy_depth(gl, &self.copied);
        self.resume(gl);
        Ok(self.copied.depth)
    }

    /// The depth of the finished scene, for lines that it hides; *into* takes what is drawn next.
    pub fn depth_after(&mut self, gl: &Gl, into: u32) -> Result<u32, String> {
        let depth = self.copy_depth(gl)?;
        gl.glBindFramebuffer(FRAMEBUFFER, into);
        Ok(depth)
    }

    /// Keep the light of this picture for the next one; its texture, read smoothly.
    pub fn keep(&mut self, gl: &Gl) -> Result<u32, String> {
        let is_new = self.last.buffer == 0 || self.last.size != self.frame.size;
        self.last.ready(gl, self.frame.size, 0)?;
        if is_new {
            gl.glBindTexture(TEXTURE_2D, self.last.colors[0]);
            for what in [TEXTURE_MIN_FILTER, TEXTURE_MAG_FILTER] {
                gl.glTexParameteri(TEXTURE_2D, what, LINEAR);
            }
        }
        let smoothed = self.over_time.as_ref().filter(|_| self.is_smoothed);
        smoothed.map_or(&self.frame, |own| own.done()).copy(gl, self.last.buffer);
        self.resume(gl);
        Ok(self.last.colors[0])
    }

    fn ready_to_copy(&mut self, gl: &Gl) -> Result<(), String> {
        let is_new = self.copied.buffer == 0 || self.copied.size != self.frame.size;
        self.copied.ready(gl, self.frame.size, 0)?;
        if is_new {
            gl.glBindTexture(TEXTURE_2D, self.copied.colors[0]);
            for what in [TEXTURE_MIN_FILTER, TEXTURE_MAG_FILTER] {
                gl.glTexParameteri(TEXTURE_2D, what, LINEAR);
            }
        }
        Ok(())
    }

    /// Let the eye look at the scene of *light* as it is drawn so far, before what is only air and
    /// dust: how far it brightens this picture. *seconds*: of any clock; not *moves*: a still. A
    /// new model needs a new `take`.
    pub fn look(
        &mut self,
        gl: &Gl,
        light: &Light,
        seconds: f64,
        moves: bool,
    ) -> Result<f64, String> {
        let model = light.game.as_ref().map(|own| own.model);
        let Some(taken) = self.taken.as_mut().filter(|own| model == Some(own.model)) else {
            return Ok(1.0);
        };
        let (before, share) = self.before;
        let Some(eye) = &mut taken.eye else {
            taken.bright = before + (1.0 - before) * share;
            return Ok(taken.bright);
        };
        let mut scene = &self.frame;
        if scene.samples > 0 {
            self.linear.ready(gl, scene.size, 0)?;
            scene.average(gl, &self.linear);
            scene = &self.linear;
        }
        let own = eye.look(gl, scene, seconds, moves)?;
        taken.bright = before + (own - before) * share;
        let bright = taken.bright;
        self.resume(gl);
        Ok(bright)
    }

    /// By what a colour without light is divided in the picture that `look` saw last
    /// (GetUnshadedExposureFactor of Anno 117). 1: there is no eye.
    pub fn direct(&self) -> f64 {
        let (before, share) = self.before;
        let eye = self.taken.as_ref().and_then(|own| own.eye.as_ref());
        let own = eye.and_then(Eye::direct).unwrap_or(1.0);
        before + (own - before) * share
    }

    /// Let the scene's parts say how far they moved, into what is bound then: the ways to the
    /// screen now and before, and the depth of the scene. Before `settle`. *goes_on*: `OverTime::begin`.
    pub fn moved(
        &mut self,
        gl: &Gl,
        camera: &Camera,
        goes_on: bool,
    ) -> Result<Option<([Matrix; 2], u32)>, String> {
        let Some(own) = &mut self.over_time else { return Ok(None) };
        own.begin(gl, self.frame.size, goes_on)?;
        Ok(Some((own.ways(camera), self.frame.depth)))
    }

    /// Smooth the edges of the finished scene with the pictures before it. *camera*: without the
    /// shift that the scene was drawn with.
    pub fn settle(&mut self, gl: &Gl, more: &More, camera: &Camera) -> Result<(), String> {
        let Some(own) = &mut self.over_time else { return Ok(()) };
        gl.glBindVertexArray(self.array);
        self.is_smoothed = own.run(gl, more, &self.frame, camera)?;
        Ok(())
    }

    /// Put the scene into the framebuffer *into*, over *background* with the ground's *floor*
    /// on it. *light*: what it was drawn with. Only with one sample a pixel its depth goes along.
    pub fn end(
        &mut self,
        gl: &Gl,
        into: u32,
        background: [f32; 3],
        floor: Option<&Floor>,
        light: &Light,
    ) -> Result<(), String> {
        self.compose(gl, (into, false), background, floor, light)
    }

    /// The first part of `end`: the picture has its colours, and the depth of the scene goes along
    /// with any number of samples. What is drawn now, in plain colours, stands in the scene.
    pub fn colors(
        &mut self,
        gl: &Gl,
        into: u32,
        background: [f32; 3],
        floor: Option<&Floor>,
        light: &Light,
    ) -> Result<(), String> {
        self.compose(gl, (into, true), background, floor, light)
    }

    /// *keeps*: with several samples each has a colour and a depth of its own, for `leave`; else
    /// their average goes straight into the framebuffer *into*.
    fn compose(
        &mut self,
        gl: &Gl,
        (into, keeps): (u32, bool),
        background: [f32; 3],
        floor: Option<&Floor>,
        light: &Light,
    ) -> Result<(), String> {
        let Self {
            frame,
            shown,
            averaged,
            linear,
            programs,
            curves,
            taken,
            steps,
            seen,
            noise,
            array,
            ..
        } = self;
        let smoothed = self.over_time.as_ref().filter(|_| self.is_smoothed);
        let light_of = smoothed.map_or(&*frame, OverTime::done);
        let many = frame.samples > 0;
        let model = light.game.as_ref().map(|own| own.model);
        let mut taken = taken.as_mut().filter(|own| model == Some(own.model));
        gl.glBindVertexArray(*array);
        let air = |own: &Shimmering| seen.filter(|one| own.shows(&one.projection, &one.view));
        let air = taken.as_ref().and_then(|own| own.shimmering.as_ref()).and_then(air);
        let has_steps = |own: &&mut Taken| own.sharpening.is_some() || own.bloom.is_some();
        if many && (air.is_some() || taken.as_ref().is_some_and(has_steps)) {
            linear.ready(gl, frame.size, 0)?;
            frame.average(gl, linear);
        }
        let [mut scene, mut glow] = [light_of.colors[0], light_of.colors[1]];
        let mut many_colors = many;
        let even = if many { &*linear } else { light_of };
        let mut lit = Lit { scene: even.colors[0], glow: even.colors[1], size: frame.size };
        if let Some(own) = taken.as_mut().and_then(|own| own.sharpening.as_mut()) {
            lit.scene = own.run(gl, frame, even)?;
            (scene, glow, many_colors) = (lit.scene, lit.glow, false);
        }
        let shimmering = taken.as_mut().and_then(|own| own.shimmering.as_mut());
        if let Some((own, seen)) = shimmering.zip(air) {
            lit.scene = own.run(gl, lit.scene, frame, &seen, light.day)?;
            (scene, glow, many_colors) = (lit.scene, lit.glow, false);
        }
        let made = match &taken {
            Some(Taken { bloom: Some(own), dirt, grade, bright, .. }) => {
                steps.run(gl, own, lit, grade.as_ref(), *dirt, *bright)?
            }
            _ => Made::default(),
        };
        let grade = taken.as_ref().and_then(|own| own.grade.as_ref());
        let bright = taken.as_ref().map_or(1.0, |own| own.bright);
        let averages = many && !keeps;
        let which = match many {
            true => usize::from(many_colors) + if averages { AVERAGES } else { 1 },
            false => 0,
        };
        let program = ready(gl, programs, curves.as_ref(), which)?;
        if many && !averages {
            shown.ready(gl, frame.size, frame.samples)?;
            averaged.ready(gl, frame.size, 0)?;
            shown.begin(gl, 1);
        } else {
            gl.glBindFramebuffer(FRAMEBUFFER, into);
            gl.glViewport(0, 0, frame.size[0], frame.size[1]);
        }
        let noise = noise.filter(|own| model == Some(own.2));
        let [first, second, dirt] = made.pictures;
        let kind = if many_colors { frame.kind() } else { TEXTURE_2D };
        gl.glUseProgram(program.id);
        for (unit, kind, texture) in [
            (0, kind, scene),
            (1, kind, glow),
            (2, frame.kind(), frame.depth),
            (4, TEXTURE_2D, first),
            (5, TEXTURE_2D, second),
            (6, TEXTURE_2D, dirt),
            (7, TEXTURE_2D, noise.map_or(0, |own| own.0)),
        ] {
            gl.glActiveTexture(TEXTURE0 + unit);
            gl.glBindTexture(kind, texture);
        }
        program.set(gl, &grade::settings(gl, grade));
        program.set(gl, &made.settings());
        program.set(gl, &ground::settings(floor));
        let samples = if many_colors { frame.samples } else { 1 };
        let noise = noise.map_or(0.0, |own| own.1);
        program.set(gl, &settings(light, background, samples, frame.size[1], noise, bright));
        gl.glDisable(BLEND);
        gl.glDisable(CULL_FACE);
        gl.glDisable(POLYGON_OFFSET_FILL);
        if averages {
            gl.glDisable(DEPTH_TEST)
        } else {
            gl.glEnable(DEPTH_TEST)
        }
        gl.glDepthFunc(ALWAYS);
        gl.glDepthMask(1);
        // SAFETY: the context is current on this thread (`Gl::load`); the array that is bound
        // has no streams, the shader makes the corners from their numbers.
        unsafe { (gl.glDrawArrays)(TRIANGLES, 0, 3) };
        gl.glBindVertexArray(0);
        gl.glDepthFunc(LESS);
        gl.glEnable(DEPTH_TEST);
        gl.glActiveTexture(TEXTURE0);
        Ok(())
    }

    /// The other part: one colour a pixel, in the framebuffer *into*.
    pub fn leave(&self, gl: &Gl, into: u32) {
        let Self { frame, shown, averaged, .. } = self;
        if frame.samples > 0 {
            // Averaged straight into a window, a driver may make it brighter.
            shown.copy(gl, averaged.buffer);
            averaged.copy(gl, into);
        }
    }

    fn forget_programs(&mut self, gl: &Gl) {
        for program in self.programs.iter_mut().filter_map(Option::take) {
            gl.glDeleteProgram(program.id);
        }
    }

    pub fn forget(&mut self, gl: &Gl) {
        self.take(gl, None);
        self.steps.forget(gl);
        self.over_time.iter_mut().for_each(|own| own.forget(gl));
        let Self { frame, shown, averaged, linear, copied, last, .. } = self;
        [frame, shown, averaged, linear, copied, last].into_iter().for_each(|own| own.forget(gl));
        self.forget_programs(gl);
        gl.deletes_texture(self.noise.take().map_or(0, |own| own.0));
        gl.deletes_array(self.array);
        self.array = 0;
    }
}

/// The program for one sample a pixel (0), several of depth alone (1) or several (2), and from
/// `AVERAGES` on for the average of several, without depth: whose colours are averaged already,
/// or not yet.
fn ready<'a>(
    gl: &Gl,
    programs: &'a mut [Option<Program>; PROGRAMS],
    curves: Option<&Curves>,
    which: usize,
) -> Result<&'a mut Program, String> {
    let own = &mut programs[which];
    if own.is_none() {
        *own = Some(Program::new(gl, SCREEN, &source(curves, which))?);
    }
    own.as_mut().ok_or_else(|| "no program".into())
}

fn source(curves: Option<&Curves>, which: usize) -> String {
    let is = |own: bool| if own { "1" } else { "0" };
    // gl_SampleID, which runs the shader once a sample, needs GLSL 4.00.
    [
        ("@ONCE_A_PIXEL@", is(which >= AVERAGES)),
        ("@VERSION@", if which > 0 { "400" } else { "330" }),
        ("@MULTISAMPLED_COLOR@", is(which == 2 || which == AVERAGES + 1)),
        ("@MULTISAMPLED_DEPTH@", is(which > 0)),
    ]
    .iter()
    .fold(curves::into(&grade::into(&ground::into(FRAGMENT)), curves), |text, (mark, own)| {
        text.replace(mark, own)
    })
}

fn settings(
    light: &Light,
    background: [f32; 3],
    samples: i32,
    height: i32,
    noise: f32,
    bright: f64,
) -> Settings {
    let one = |own: f32| Value::Floats(1, vec![own]);
    let whole = |own: i32| Value::Ints(1, vec![own]);
    // Without a game's light nothing of this is asked.
    let game = light.game.as_ref();
    let (model, tone) = game.map_or((0, [1.0; 3]), |own| {
        // A white that lies no higher than the end of the straight part leaves no bend to work out.
        let white = own.white.max(own.brightest + 0.001);
        (own.model as i32, [(f64::from(own.exposure) * bright) as f32, own.brightest, white])
    });
    let own = [
        ("u_background", Value::Floats(3, background.to_vec())),
        ("u_game_light", whole(model)),
        ("u_exposure", one(tone[0])),
        ("u_tm_lows", Value::Floats(2, game.map_or([0.0; 2], |own| own.lows).to_vec())),
        ("u_tm_max", one(tone[1])),
        ("u_tm_white", one(tone[2])),
        ("u_samples", whole(samples)),
        ("u_frame_height", whole(height)),
        ("u_noise_strength", one(noise)),
    ];
    let units = UNITS.map(|(name, unit)| (name, whole(unit)));
    own.into_iter().chain(units).map(|(name, value)| (name.to_owned(), value)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::versions;

    #[test]
    fn the_shaders_know_the_games_by_these_numbers() {
        let is = |text: &str, wanted: String| assert!(text.contains(&wanted), "{wanted}");
        let (roman, steam) = (Model::Anno117 as i32, Model::Anno1800 as i32);
        is(versions::FRAGMENT, format!("is_117 = u_game_light == {roman};"));
        for model in [roman, steam] {
            is(FRAGMENT, format!("u_game_light == {model} ? game_tonemap("));
        }
    }

    #[test]
    fn no_mark_is_left_in_the_shader() {
        assert!((0..PROGRAMS).all(|which| !source(None, which).contains('@')));
    }
}
