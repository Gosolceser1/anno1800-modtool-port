//! The small waves of Anno 117: one band of the ocean simulation (ocean_simulation.fx), with
//! drawn pictures in the place of its compute shaders, one for each dispatch and each step of the
//! Fourier transform. The twin of app/water_ripples_117.py.
//!
//! The slopes stand for cWaveGradients. A box filter makes their smaller sizes: at half the size
//! that is what generate_mips.fx does, the only shader with such an output. Its call for this
//! picture is NOT FOUND.
use std::f64::consts::{PI, TAU};
use std::fmt::Write;

use anno_files::ripples_117::Ripples as Rules;

use crate::gl::*;
use crate::measure::SCREEN;
use crate::program::Program;
use crate::scene::{Settings, Value};
use crate::targets::{Target, beside};
use crate::textures::sharpest;

const SHADERS: [&str; 4] = [
    include_str!("../shaders/ripples_117_spectrum.frag"),
    include_str!("../shaders/ripples_117_waves.frag"),
    include_str!("../shaders/ripples_117_turns.frag"),
    include_str!("../shaders/ripples_117_slopes.frag"),
];
const LAYERS: u32 = 0x8C1A; // GL_TEXTURE_2D_ARRAY
const RG32F: i32 = 0x8230;

pub struct Ripples {
    /// Spectrum, waves, turns, slopes.
    programs: Vec<Program>,
    spectrum: Target,
    waves: Target,
    columns: Target,
    height: Target,
    spare: [Target; 2],
    slopes: u32,
    buffer: u32,
    array: u32,
    size: i32,
    start: f64,
    seconds: Option<f64>,
    /// The way that the wind blows to, and the one that the spectrum was made for.
    wind: [f64; 2],
    made_for: Option<[f64; 2]>,
    /// What the water has to be told of them.
    pub told: Settings,
}

/// The numbers that every pass begins with.
fn head(own: &Rules) -> String {
    let mut text = String::from("#version 330 core\n");
    let (whole, floats): (Vec<_>, Vec<_>) =
        own.numbers.iter().partition(|own| own.0.starts_with("tea_"));
    for (name, number) in whole {
        _ = writeln!(text, "const uint {name} = {}u;", *number as u32);
    }
    let [least, most] = own.waves;
    let more = [
        ("PI", PI),
        ("TWOPI", TAU),
        ("PATCH", own.patch),
        ("MIN_K", least),
        ("MAX_K", most),
        ("FETCH", own.fetch),
        ("WIND_SPEED", own.wind_speed),
        ("OCEAN_DEPTH", own.depth),
        ("DIRECTIONALITY", own.directionality),
    ];
    let floats = floats.into_iter().map(|own| (own.0.as_str(), own.1));
    for (name, number) in floats.chain(more) {
        _ = writeln!(text, "const float {name} = {number:?};");
    }
    _ = writeln!(text, "uniform vec2 u_wind_to;"); // WindDirection
    _ = writeln!(text, "const int SIZE = {};", own.size);
    _ = writeln!(text, "const uint SEED = {}u;\nconst uint BAND = {}u;", own.seed, own.band);
    text
}

impl Ripples {
    /// *limit*: as for `Textures::new`; model_water.fx reads the slopes through cAnisoWrapSampler.
    pub fn new(gl: &Gl, rules: &Rules, limit: Option<f32>) -> Result<Self, String> {
        beside(gl, || Self::made(gl, rules, sharpest(gl, limit)))
    }

    fn made(gl: &Gl, rules: &Rules, sharpness: f32) -> Result<Self, String> {
        let head = head(rules);
        let programs = SHADERS.iter().map(|own| Program::new(gl, SCREEN, &format!("{head}{own}")));
        let programs = programs.collect::<Result<Vec<_>, _>>()?;
        let size = rules.size as i32;
        // 16-bit speeds shift the phases, so the formats are those of the engine.
        let target = |format| {
            let mut own = Target::new(format, 1, false);
            own.ready(gl, [size; 2], 0).map(|()| own)
        };
        let floats = |own: &[f64]| {
            Value::Floats(own.len() as u8, own.iter().map(|&own| own as f32).collect())
        };
        let mut own = Self {
            programs,
            spectrum: target(RGBA16F)?,
            waves: target(RG16F)?,
            columns: target(RG16F)?,
            height: target(R16F)?,
            spare: [target(RG32F)?, target(RG32F)?],
            slopes: 0,
            buffer: 0,
            array: 0,
            size,
            start: rules.start,
            seconds: None,
            wind: rules.wind,
            made_for: None,
            told: vec![
                ("u_water_caustic".into(), floats(&rules.caustic())),
                ("u_water_caustic_curve".into(), floats(&rules.caustic_curve())),
            ],
        };
        let good = {
            gl.makes_array(&mut own.array);
            gl.glActiveTexture(TEXTURE0);
            gl.makes_texture(&mut own.slopes);
            gl.glBindTexture(LAYERS, own.slopes);
            gl.has_deep(LAYERS, 0, RG16F, [size, size, 1], RGBA);
            for (what, value) in [
                (MAX_LEVEL, rules.sizes as i32 - 1),
                (TEXTURE_MIN_FILTER, LINEAR_MIPMAP_LINEAR),
                (TEXTURE_MAG_FILTER, LINEAR),
                (WRAP_S, REPEAT),
                (WRAP_T, REPEAT),
            ] {
                gl.glTexParameteri(LAYERS, what, value);
            }
            if sharpness > 1.0 {
                gl.glTexParameterf(LAYERS, ANISOTROPY, sharpness);
            }
            gl.glBindTexture(LAYERS, 0);
            gl.makes_frame(&mut own.buffer);
            gl.glBindFramebuffer(FRAMEBUFFER, own.buffer);
            gl.glFramebufferTextureLayer(FRAMEBUFFER, COLOR_PLACE, own.slopes, 0, 0);
            gl.glCheckFramebufferStatus(FRAMEBUFFER) == FRAMEBUFFER_COMPLETE
        };
        if good {
            return Ok(own);
        }
        own.forget(gl);
        Err("the ripples: the card cannot draw them".into())
    }

    /// The *way* that the wind blows to now, x and z of the game: the waves run with it. The game makes their spectrum
    /// anew with every picture, from the wind that all others have too (0x142357470, 0x14235747a; 0x1423548f4).
    pub fn blows(&mut self, way: [f64; 2]) {
        if self.wind != way {
            (self.wind, self.seconds) = (way, None);
        }
    }

    /// Lay the slopes as they are after so many *seconds* into the texture *unit*.
    pub fn lay(&mut self, gl: &Gl, seconds: f64, unit: u32) {
        if self.seconds != Some(seconds) {
            beside(gl, || self.draw(gl, seconds));
        }
        gl.glActiveTexture(TEXTURE0 + unit);
        gl.glBindTexture(LAYERS, self.slopes);
        gl.glActiveTexture(TEXTURE0);
    }

    fn draw(&mut self, gl: &Gl, seconds: f64) {
        gl.glDisable(DEPTH_TEST);
        gl.glDisable(BLEND);
        gl.glDisable(CULL_FACE);
        gl.glBindVertexArray(self.array);
        let whole = |name: &str, own: i32| (name.to_owned(), Value::Ints(1, vec![own]));
        let mut draw = |pass: usize, into: u32, from: u32, mut own: Settings| {
            own.push(whole("u_input", 0));
            let program = &mut self.programs[pass];
            gl.glBindFramebuffer(FRAMEBUFFER, into);
            gl.glViewport(0, 0, self.size, self.size);
            gl.glUseProgram(program.id);
            gl.glActiveTexture(TEXTURE0);
            gl.glBindTexture(TEXTURE_2D, from);
            program.set(gl, &own);
            // SAFETY: the context is current on this thread (`Gl::load`); the array that is bound
            // has no streams, the shader makes the corners from their numbers.
            unsafe { (gl.glDrawArrays)(TRIANGLES, 0, 3) };
        };
        if self.made_for != Some(self.wind) {
            let wind = Value::Floats(2, self.wind.map(|own| own as f32).into());
            draw(0, self.spectrum.buffer, 0, vec![("u_wind_to".to_owned(), wind)]);
            self.made_for = Some(self.wind);
        }
        let now = Value::Floats(1, vec![(self.start + seconds) as f32]);
        let now = vec![("u_seconds".to_owned(), now)];
        draw(1, self.waves.buffer, self.spectrum.colors[0], now);
        // Along the columns, then along the rows.
        for (rows, from, into) in
            [(0, &self.waves, &self.columns), (1, &self.columns, &self.height)]
        {
            let (mut from, mut part, mut next) = (from.colors[0], 1, 0);
            while part < self.size {
                let is_last = part * 2 == self.size;
                let target = if is_last { into } else { &self.spare[next] };
                let settings = vec![
                    whole("u_part", part),
                    whole("u_rows", rows),
                    whole("u_last", i32::from(is_last && rows == 1)),
                ];
                draw(2, target.buffer, from, settings);
                from = target.colors[0];
                (part, next) = (part * 2, 1 - next);
            }
        }
        draw(3, self.buffer, self.height.colors[0], Settings::new());
        self.seconds = Some(seconds);
        gl.glBindTexture(LAYERS, self.slopes);
        gl.glGenerateMipmap(LAYERS);
        gl.glBindTexture(LAYERS, 0);
        gl.glBindVertexArray(0);
    }

    pub fn forget(&mut self, gl: &Gl) {
        let targets = [&mut self.spectrum, &mut self.waves, &mut self.columns, &mut self.height];
        targets.into_iter().chain(&mut self.spare).for_each(|own| own.forget(gl));
        self.programs.iter().for_each(|own| gl.glDeleteProgram(own.id));
        gl.deletes_frame(self.buffer);
        gl.deletes_texture(self.slopes);
        gl.deletes_array(self.array);
    }
}
