//! Particle effects of both games (.rdp): a finished simulation, tick by tick. The twin of
//! app/particle_rdp.py, whose notes say where each rule comes from in the shipped shader.
//!
//! The header and the materials are XML whose tags all close with `</>`; the arrays are
//! `CDATA[`, a length of four bytes, the bytes and `]`.
use std::collections::{HashMap, HashSet};

use crate::game::{Game, Which};
use crate::operands::{float, loads, place, pointed, written};
use crate::program::Program;

/// How much brighter `ColorBoost` makes a material: (own * factor / parts) ^ power + plain.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Boost {
    factor: f64,
    parts: f64,
    power: f64,
    plain: f64,
}

impl Boost {
    /// Anno 1800 0x14f9c75a0, field +0x54; Anno 117 0x142632400, field +0xd0.
    fn read(program: &Program, which: Which) -> Option<Self> {
        let [factor, parts, power, plain] = match which {
            Which::Anno1800 => {
                let [power] = loads(program, 0x1_4F9C_75B4, "f30f100d????????31ed48896a38", [8])?;
                let sum = "f30f5905????????f30f5e05????????e8????????f30f5805????????f30f114354";
                let [factor, parts, plain] = loads(program, 0x1_4F9C_75EA, sum, [8, 16, 29])?;
                [factor, parts, power, plain]
            }
            Which::Anno117 => {
                let sum =
                    "c5fa590d????????c5f25e05????????c5fa100d????????e8????????c5fa5805????????";
                loads(program, 0x1_4263_2482, sum, [8, 16, 24, 37])?
            }
        };
        (parts > 0.0).then_some(Self { factor, parts, power, plain })
    }

    fn of(&self, own: i64) -> f64 {
        (own as f64 * self.factor / self.parts).powf(self.power) + self.plain
    }
}

/// What a material has before its file says something: all that is not zero or empty.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Usual {
    crop: [f64; 4],
    movie_fps: f64,
    motion_multiplier: f64,
}

impl Usual {
    /// Anno 1800 0x141edc370, where the crop is loaded at once; Anno 117 0x142634e80, which stores its last two numbers
    /// after a zero for the first two.
    fn read(program: &Program, which: Which) -> Option<Self> {
        let (crop, numbers) = match which {
            Which::Anno1800 => {
                let (at, code) =
                    program.located(0x1_41ED_C586, "0f2805????????0f294520c7453000000000")?;
                let own: [u8; 16] = pointed(program, at, &code, 7, 7)?;
                let crop =
                    [0, 4, 8, 12].map(|at| float([own[at], own[at + 1], own[at + 2], own[at + 3]]));
                (
                    crop,
                    written(
                        program,
                        0x1_41ED_C5A7,
                        "c74550????????c74554????????4c894558",
                        [3, 10],
                    )?,
                )
            }
            Which::Anno117 => {
                let crop = "33c0894170488901c74108????????c7410c????????80611020";
                let [wide, high] = written(program, 0x1_4263_4E80, crop, [11, 18])?.map(float);
                let numbers = "c74130????????c74134????????48894178";
                ([0.0, 0.0, wide, high], written(program, 0x1_4263_4EC6, numbers, [3, 10])?)
            }
        };
        let [movie_fps, motion_multiplier] = numbers.map(float);
        Some(Self { crop, movie_fps, motion_multiplier })
    }

    fn material(self) -> Material {
        let Self { crop, movie_fps, motion_multiplier } = self;
        Material { crop, movie_fps, motion_multiplier, ..Material::default() }
    }
}

/// The fields without which the game drops the effect. Its readers call for one name after the other, and only of these
/// is the answer of the call looked at. Anno 1800 0x141edac80, 0x141edc370, 0x141ede250, 0x141edb0f0; Anno 117
/// 0x14262d810, 0x14262f690, 0x142633490, 0x14262dda0. (The arrays T_... are none of them: only a wrong length counts.)
fn required(program: &Program, which: Which) -> Option<Vec<String>> {
    // Where the first name of a row is loaded, and how many bytes the row has.
    let rows = match which {
        Which::Anno1800 => [
            (0x1_41ED_AEF2, "4d8d442404488d15????????498bcfe8????????24018845", 0xC3),
            (0x1_41ED_C48F, "4533c0488d15????????488bcee8????????0fb6f84080e701", 0x20),
            (0x1_41ED_E2A6, "4c8d456f488d15????????498bcee8????????0fb6f84080e701", 0x1A),
            (0x1_41ED_E3D0, "4c8b45a7488d15????????498bcee8????????4022f88b456f", 0x4D),
            (0x1_41ED_B13B, "4c8d456f488d15????????488bcee8????????448b756f0fb6f8", 0x1A),
        ],
        Which::Anno117 => [
            (0x1_4262_D9BA, "488d05????????488945d048c745d80a000000c5f81045d0", 0x1FA),
            (0x1_4262_F7D6, "488d1d????????48895da048c745a8090000004533c0488d55a0", 0x28),
            (0x1_4263_34ED, "488d05????????488944243048c74424380d0000004533c9", 0x2F),
            (0x1_4263_354E, "488d05????????488944243048c744243808000000448bcf", 0x8D),
            (0x1_4262_DDEB, "48c745cf0e000000488d05????????488945c74c8d4577", 0x38),
        ],
    };
    let mut found = Vec::new();
    for (at, code, size) in rows {
        let (start, _) = program.located(at, code)?;
        let row = program.read(start, size)?;
        let names: Vec<(usize, String)> = (0..row.len())
            .filter_map(|at| {
                let is_load =
                    row.get(at..at + 7)?.starts_with(&[0x48, 0x8D]) && row[at + 2] & 0xC7 == 0x05;
                let target = is_load.then(|| place(start, &row, at + 7, at + 7))??;
                Some((at + 7, program.text(target)?))
            })
            .collect();
        let before = found.len();
        for (own, (at, name)) in names.iter().enumerate() {
            let end = names.get(own + 1).map_or(row.len(), |next| next.0);
            let call = row[*at..end].iter().position(|&byte| byte == 0xE8)?;
            if is_looked_at(&row[(at + call + 5).min(end)..end]) {
                found.push(name.clone());
            }
        }
        if found.len() == before {
            return None;
        }
    }
    Some(found)
}

/// Whether the instructions after a call take its answer (al): and, movzx, test; one may stand before them.
fn is_looked_at(code: &[u8]) -> bool {
    let takes = |code: &[u8]| {
        let code =
            if code.first().is_some_and(|own| own & 0xF0 == 0x40) { &code[1..] } else { code };
        matches!(
            code,
            [0x24, 1, ..] | [0x20, 0x45, ..] | [0x22, ..] | [0x0F, 0xB6, ..] | [0x84, ..]
        )
    };
    // mov r14d, [rbp + ..]: the number itself is fetched first.
    takes(code) || matches!(code, [0x44, 0x8B, _, _, rest @ ..] if takes(rest))
}

/// What the numbers in a file are worth, from the instructions that load it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Units {
    /// A stored position is multiplied by it.
    position: f64,
    /// A smaller extent is raised to this.
    least_extent: f64,
    /// Of an angle, which is a byte.
    angle: f64,
    boost: Boost,
    usual: Usual,
    /// Read once for each game and kept to the end of the program.
    required: &'static [String],
}

impl Units {
    pub(crate) fn read(game: &Game) -> Result<Self, String> {
        let program = Program::open(&game.exe())?;
        let boost = Boost::read(&program, game.which);
        let usual = Usual::read(&program, game.which);
        let required =
            required(&program, game.which).ok_or("NOT FOUND: the fields that a .rdp must have")?;
        // Positions, the least extent, then a whole turn and what it is divided by.
        let found = match game.which {
            Which::Anno1800 => Self::of(
                &program,
                (0x1_41ED_B577, "f3440f1015????????f3440f100d????????0f1f8000000000", 9),
                (0x1_41ED_B012, "f30f100d????????f30f5fd9f30f105704f30f5fd1", 8),
                (0x1_41ED_BB06, "f30f100d????????f30f1015????????f3440f1025", [8, 16]),
            ),
            Which::Anno117 => Self::of(
                &program,
                (0x1_4262_E2E7, "c57a102d????????c57a1025????????c57a1035", 8),
                (0x1_4262_DCC1, "c5fa101d????????c5fa5fe3c5fa104704c5fa5fd3", 8),
                (0x1_4262_EA2A, "c5fa1015????????c5fa101d????????c57a102d", [8, 16]),
            ),
        };
        found
            .zip(boost.zip(usual))
            .map(|(own, (boost, usual))| Self {
                boost,
                usual,
                required: Vec::leak(required),
                ..own
            })
            .ok_or_else(|| "NOT FOUND: the units of a .rdp".into())
    }

    fn of(
        program: &Program,
        (at, code, end): (u64, &str, usize),
        least: (u64, &str, usize),
        angle: (u64, &str, [usize; 2]),
    ) -> Option<Self> {
        let [position] = loads(program, at, code, [end])?;
        let [least_extent] = loads(program, least.0, least.1, [least.2])?;
        let [turn, parts] = loads(program, angle.0, angle.1, angle.2)?;
        // `read` puts these and the names in.
        let boost = Boost { factor: 0.0, parts: 0.0, power: 0.0, plain: 0.0 };
        let usual = Usual { crop: [0.0; 4], movie_fps: 0.0, motion_multiplier: 0.0 };
        let own = Self { position, least_extent, angle: turn / parts, boost, usual, required: &[] };
        (position > 0.0 && least_extent > 0.0 && own.angle > 0.0 && own.angle.is_finite())
            .then_some(own)
    }
}
const MOST_FRAMES: usize = 256; // the number of the first one is stored in a byte
const LONGEST_LIFE: usize = 255; // for the same reason
const CDATA: &[u8] = b"CDATA[";
const CLOSE: &[u8] = b"</>";

/// How the particles of one material are drawn; without a field in the file, as the game has it.
#[derive(Clone, Debug, PartialEq)]
pub struct Material {
    pub order: i64,
    color_boost: i64,
    /// What `color_boost` stands for: so many times brighter.
    pub boost: f64,
    /// 0: they keep their own turn, 1: they face the camera, 2: they do so upright.
    pub view_aligned: i64,
    pub additive: bool,
    pub refractive: bool,
    pub wave_particle: bool,
    pub churn_particle: bool,
    /// Pictures in a second; 0: once in the life of a particle; -1: only *crop* of the sheet.
    pub movie_fps: f64,
    pub crop: [f64; 4],
    /// 1: a marching line, 2: a trail.
    pub line_type: i64,
    pub line_length: f64,
    pub line_tiling: f64,
    pub center_offset: [f64; 2],
    pub movie_tex_path: String,
    pub movie_norm_path: String,
    pub albedo_ramp_path: String,
    pub emissive_ramp_path: String,
    // Anno 117 only, from here on.
    pub lightmap_rtbk_path: String,
    pub lightmap_lbtf_path: String,
    pub motion_path: String,
    pub motion_multiplier: f64,
    pub disable_view_angle_fade: bool,
    pub distance_fade: bool,
    pub opaque: bool,
    /// Lit by every lamp at each pixel, not by the two strongest at the middle of the effect.
    pub complex_light: bool,
    /// Metres that the light map moves a pixel in depth (particle_bindless.fx 1943), so that it does not end in a
    /// straight line at a rock; not 0: 0x142552ac1. 0 where the file is silent: 0x14263234a.
    pub depth_scale: f64,
}

impl Default for Material {
    fn default() -> Self {
        Self {
            order: 0,
            color_boost: 0,
            boost: 1.0,
            view_aligned: 0,
            additive: false,
            refractive: false,
            wave_particle: false,
            churn_particle: false,
            movie_fps: 0.0,
            crop: [0.0; 4],
            line_type: 0,
            line_length: 0.0,
            line_tiling: 0.0,
            center_offset: [0.0; 2],
            movie_tex_path: String::new(),
            movie_norm_path: String::new(),
            albedo_ramp_path: String::new(),
            emissive_ramp_path: String::new(),
            lightmap_rtbk_path: String::new(),
            lightmap_lbtf_path: String::new(),
            motion_path: String::new(),
            motion_multiplier: 0.0,
            disable_view_angle_fade: false,
            distance_fade: false,
            opaque: false,
            complex_light: false,
            depth_scale: 0.0,
        }
    }
}

impl Material {
    pub fn boost(&self) -> f64 {
        self.boost
    }
    /// Not what only bends the picture behind it or goes into the water.
    pub fn draws_colour(&self) -> bool {
        !(self.refractive || self.wave_particle || self.churn_particle)
    }
    pub fn bends_scene(&self) -> bool {
        self.refractive && !(self.wave_particle || self.churn_particle)
    }

    fn take(&mut self, name: &str, text: &str) -> Result<bool, String> {
        let number = || number(text, name);
        let whole = || number().map(|value| value as i64);
        let yes = || number().map(|value| value != 0.0);
        let words = || text.to_owned();
        match name {
            "Order" => self.order = whole()?,
            "ColorBoost" => self.color_boost = whole()?,
            "ViewAligned" => self.view_aligned = whole()?,
            "Additive" => self.additive = yes()?,
            "Refractive" => self.refractive = yes()?,
            "WaveParticle" => self.wave_particle = yes()?,
            "ChurnParticle" => self.churn_particle = yes()?,
            "MovieFPS" => self.movie_fps = number()?,
            "LineType" => self.line_type = whole()?,
            "LineLength" => self.line_length = number()?,
            "LineTiling" => self.line_tiling = number()?,
            "MovieTexPath" => self.movie_tex_path = words(),
            "MovieNormPath" => self.movie_norm_path = words(),
            "AlbedoRampPath" => self.albedo_ramp_path = words(),
            "EmissiveRampPath" => self.emissive_ramp_path = words(),
            "LightmapRTBkPath" => self.lightmap_rtbk_path = words(),
            "LightmapLBtFPath" => self.lightmap_lbtf_path = words(),
            "MovieMotionPath" => self.motion_path = words(),
            "MovieMotionMultiplier" => self.motion_multiplier = number()?,
            "DisableViewAngleFade" => self.disable_view_angle_fade = yes()?,
            "DistanceFade" => self.distance_fade = yes()?,
            "OpaqueWithDepth" => self.opaque = yes()?,
            "ComplexLighting" => self.complex_light = yes()?,
            "DepthScale" => self.depth_scale = number()?,
            _ => return Ok(false),
        }
        Ok(true)
    }
}

/// What a particle is at one tick.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Tick {
    pub place: [f64; 3],
    /// x, y, z, w.
    pub turn: [f64; 4],
    pub scale: [f64; 3],
    /// Red, green, blue and how much there is, 0 to 1.
    pub color: [f64; 4],
}

/// One of the particles, for all of its time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Particle {
    pub starts: usize,
    /// The frames that it lives, and as many of them as the game's byte holds.
    pub life: usize,
    pub span: usize,
    pub first_tick: usize,
    /// The share of a frame that it comes later than the others of its frame.
    pub late: f64,
    pub material: usize,
}

/// A particle at one moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Live {
    pub index: usize,
    /// Its turn is not made one long.
    pub tick: Tick,
    pub material: usize,
    /// Frames since it was born, and that it lives.
    pub age: f64,
    pub life: f64,
}

#[derive(Clone, Debug)]
pub struct Rdp {
    pub frame_count: usize,
    /// Milliseconds.
    pub frame_time: f64,
    pub looped: bool,
    pub lighting: bool,
    pub self_occlusion: bool,
    /// Its particles are drawn the deepest first (`particle_order`).
    pub sorted: bool,
    /// A trail is there as a whole from the beginning.
    pub invincible: bool,
    pub center: [f64; 3],
    pub extents: [f64; 3],
    /// The largest size of a particle.
    pub max_scale: f64,
    pub texture_path: String,
    pub normal_map_path: String,
    pub materials: Vec<Material>,
    units: Units,
    pub particles: Vec<Particle>,
    pub ticks: Vec<Tick>,
}

/// The games go on without an array T_...; what they draw then is UNKNOWN, so it is not drawn here.
fn array<'a>(blobs: &Blobs<'a>, name: &str) -> Result<&'a [u8], String> {
    blobs.get(name).copied().ok_or_else(|| format!("no <{name}>"))
}

impl Rdp {
    /// The effect in *data*, or why the game would refuse it.
    pub fn read(data: &[u8], units: Units) -> Result<Self, String> {
        let mut reader = Reader { data, at: 0 };
        let (mut words, mut vectors) = (HashMap::new(), HashMap::new());
        let (mut blobs, mut seen) = (HashMap::new(), HashSet::new());
        let mut materials = Vec::new();
        loop {
            reader.skip_space();
            if reader.at >= data.len() {
                break;
            }
            let name = reader.open()?;
            seen.insert(name);
            match name {
                "FrameCount" | "FrameTime" | "Looped" | "ParticleCount" | "SelfOcclusion"
                | "Lighting" | "DoSort" | "Invincible" | "MaxScale" | "TotalTickCount"
                | "TexturePath" | "NormalMapPath" => {
                    words.insert(name, reader.text()?);
                }
                "Center" | "Extents" | "MaxSH" => {
                    vectors.insert(name, reader.vector([0.0; 4])?);
                }
                "Materials" => {
                    materials = reader.materials(units.usual)?;
                    materials
                        .iter_mut()
                        .for_each(|own| own.boost = units.boost.of(own.color_boost));
                }
                _ if name.starts_with("P_") || name.starts_with("T_") => {
                    blobs.insert(name, reader.blob()?);
                }
                _ => reader.skip_body()?,
            }
        }
        if let Some(name) = units.required.iter().find(|name| !seen.contains(&name[..])) {
            return Err(format!("no <{name}>"));
        }
        let value = |name: &str| words.get(name).map_or(Ok(0.0), |text| number(text, name));
        let three = |name: &str| {
            let [x, y, z, _] = vectors.get(name).copied().unwrap_or_default();
            [x, y, z]
        };
        let text = |name: &str| words.get(name).cloned().unwrap_or_default();
        let frame_count = value("FrameCount")? as usize;
        if !(1..=MOST_FRAMES).contains(&frame_count) {
            return Err(format!("{frame_count} frames"));
        }
        let mut own = Self {
            frame_count,
            frame_time: value("FrameTime")?,
            looped: value("Looped")? != 0.0,
            lighting: value("Lighting")? != 0.0,
            self_occlusion: value("SelfOcclusion")? != 0.0,
            sorted: value("DoSort")? != 0.0,
            invincible: value("Invincible")? != 0.0,
            center: three("Center"),
            extents: three("Extents"),
            max_scale: value("MaxScale")?,
            texture_path: text("TexturePath"),
            normal_map_path: text("NormalMapPath"),
            materials,
            units,
            particles: Vec::new(),
            ticks: Vec::new(),
        };
        own.take_particles(&blobs, value("ParticleCount")? as usize)?;
        own.take_ticks(&blobs, value("TotalTickCount")? as usize, value("MaxScale")?)?;
        Ok(own)
    }

    fn take_particles(&mut self, blobs: &Blobs, count: usize) -> Result<(), String> {
        let (starts, ends) = (shorts(array(blobs, "P_Starts")?), shorts(array(blobs, "P_Ends")?));
        let materials = array(blobs, "P_Materials")?;
        if [starts.len(), ends.len(), materials.len()] != [count; 3] {
            return Err(format!("{count} particles, but {} have a start", starts.len()));
        }
        let mut born = [0_usize; MOST_FRAMES];
        for &start in &starts {
            *born.get_mut(start).ok_or("a particle starts after the end")? += 1;
        }
        let (mut rank, mut ticks) = ([0_usize; MOST_FRAMES], 0);
        for ((&starts, &ends), &material) in starts.iter().zip(&ends).zip(materials) {
            let (frames, material) = (self.frame_count, usize::from(material));
            if starts >= frames || ends >= frames || material >= self.materials.len() {
                return Err(format!("a particle lives {starts}..{ends} of {frames} frames"));
            }
            let life = (ends + frames - starts) % frames + 1;
            let late = rank[starts] as f64 / born[starts] as f64 * LONGEST_LIFE as f64;
            rank[starts] += 1;
            self.particles.push(Particle {
                starts,
                life,
                span: life.min(LONGEST_LIFE),
                first_tick: ticks,
                late: late.min(LONGEST_LIFE as f64).floor() / LONGEST_LIFE as f64,
                material,
            });
            ticks += life;
        }
        Ok(())
    }

    fn take_ticks(&mut self, blobs: &Blobs, total: usize, max_scale: f64) -> Result<(), String> {
        let ticks: usize = self.particles.iter().map(|own| own.life).sum();
        if ticks != total {
            return Err(format!("{total} ticks, but the lives add up to {ticks}"));
        }
        for (name, each) in [
            ("T_Positions", 6),
            ("T_Rotations", 3),
            ("T_Scales", 3),
            ("T_Colors", 4),
            ("T_Occlusion", 4),
        ] {
            if blobs.get(name).is_some_and(|blob| blob.len() != ticks * each) {
                return Err(format!("<{name}> does not fit {ticks} ticks"));
            }
        }
        let (extents, unit) = (self.occlusion_extents(), max_scale / 255.0);
        let places = array(blobs, "T_Positions")?.as_chunks::<6>().0;
        let turns = array(blobs, "T_Rotations")?.as_chunks::<3>().0;
        let scales = array(blobs, "T_Scales")?.as_chunks::<3>().0;
        let colors = array(blobs, "T_Colors")?.as_chunks::<4>().0;
        self.ticks = (places.iter().zip(turns).zip(scales).zip(colors))
            .map(|(((place, turn), scale), &[blue, green, red, there])| Tick {
                place: std::array::from_fn(|axis| {
                    let raw = i16::from_le_bytes([place[2 * axis], place[2 * axis + 1]]);
                    f64::from(raw) * self.units.position * extents[axis] + self.center[axis]
                }),
                turn: rotation(turn.map(|angle| f64::from(angle) * self.units.angle)),
                scale: scale.map(|side| f64::from(side) * unit),
                color: [red, green, blue, there].map(|own| f64::from(own) / 255.0),
            })
            .collect();
        Ok(())
    }

    pub fn occlusion_extents(&self) -> [f64; 3] {
        self.extents.map(|own| own.max(self.units.least_extent))
    }

    /// Seconds of one run, before the time scale of the cfg.
    pub fn duration(&self) -> f64 {
        self.frame_count as f64 * self.frame_time / 1000.0
    }

    /// The frame after so many *seconds*; None when one that does not loop is not running.
    pub fn frame_at(&self, seconds: f64) -> Option<f64> {
        let duration = self.duration();
        if duration.is_nan() || duration <= 0.0 || self.particles.is_empty() {
            return None;
        }
        let mut age = seconds / duration;
        if self.looped {
            age -= age.floor();
        } else if !(0.0..1.0).contains(&age) {
            return None;
        }
        Some(age * self.frame_count as f64)
    }

    /// The particles that are there after so many *seconds*, as the vertex shader has them.
    pub fn live(&self, seconds: f64) -> Vec<Live> {
        let Some(frame) = self.frame_at(seconds) else { return Vec::new() };
        let frames = self.frame_count as f64;
        let one = |(index, own): (usize, &Particle)| {
            let at = frame - (1.0 - own.late);
            // As Python's %: never below 0.
            let age = (at - own.starts as f64 + frames).rem_euclid(frames);
            (age < own.span as f64).then(|| {
                let first = (age as usize).min(own.life - 1);
                let next = (first + 1) % self.frame_count;
                let from = self.ticks[own.first_tick + first];
                let to = if next < own.life {
                    self.ticks[own.first_tick + next]
                } else {
                    // It is gone then: no size and no colour, where it was.
                    Tick { place: from.place, turn: from.turn, ..Tick::default() }
                };
                Live {
                    index,
                    tick: between(&from, &to, at - at.floor()),
                    material: own.material,
                    age,
                    life: own.span as f64,
                }
            })
        };
        self.particles.iter().enumerate().filter_map(one).collect()
    }

    /// Every tick for the card: place and 0, turn, scale and material, colour.
    pub fn texels(&self) -> Vec<[f32; 16]> {
        let mut found = vec![[0.0; 16]; self.ticks.len()];
        for own in &self.particles {
            for at in own.first_tick..own.first_tick + own.life {
                let (tick, to) = (&self.ticks[at], &mut found[at]);
                let numbers = (tick.place.iter().chain(&[0.0]).chain(&tick.turn))
                    .chain(&tick.scale)
                    .copied()
                    .chain([own.material as f64])
                    .chain(tick.color);
                to.iter_mut().zip(numbers).for_each(|(to, value)| *to = value as f32);
            }
        }
        found
    }
}

fn between(from: &Tick, to: &Tick, share: f64) -> Tick {
    let part = |one: f64, two: f64| one + (two - one) * share;
    // The short way round.
    let dot: f64 = (0..3).map(|axis| from.turn[axis] * to.turn[axis]).sum();
    let side = if dot < 0.0 { -1.0 } else { 1.0 };
    Tick {
        place: std::array::from_fn(|at| part(from.place[at], to.place[at])),
        turn: std::array::from_fn(|at| part(from.turn[at], side * to.turn[at])),
        scale: std::array::from_fn(|at| part(from.scale[at], to.scale[at])),
        color: std::array::from_fn(|at| part(from.color[at], to.color[at])),
    }
}

/// The turn that the game makes of the three angles of a tick.
fn rotation(angles: [f64; 3]) -> [f64; 4] {
    let [(sx, cx), (sy, cy), (sz, cz)] = angles.map(|angle| (angle * 0.5).sin_cos());
    [
        sz * sy * cx - cz * cy * sx,
        sz * cy * sx - sy * cz * cx,
        -cy * sz * cx - sy * cz * sx,
        sz * sy * sx + cz * cy * cx,
    ]
}

type Blobs<'a> = HashMap<&'a str, &'a [u8]>;

fn shorts(blob: &[u8]) -> Vec<usize> {
    let pairs = blob.as_chunks::<2>().0.iter();
    pairs.map(|&pair| usize::from(u16::from_le_bytes(pair))).collect()
}

fn number(text: &str, name: &str) -> Result<f64, String> {
    text.trim().parse().map_err(|_| format!("<{name}>: not a number: {text}"))
}

struct Reader<'a> {
    data: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn rest(&self) -> &'a [u8] {
        self.data.get(self.at..).unwrap_or_default()
    }

    fn wrong<T>(&self, why: &str) -> Result<T, String> {
        Err(format!("byte {}: {why}", self.at))
    }

    fn skip_space(&mut self) {
        while matches!(self.rest(), [b' ' | b'\t' | b'\r' | b'\n', ..]) {
            self.at += 1;
        }
    }

    fn at_close(&self) -> bool {
        self.rest().starts_with(b"</")
    }

    fn open(&mut self) -> Result<&'a str, String> {
        let rest = self.rest();
        if !rest.starts_with(b"<") || self.at_close() {
            return self.wrong("no element");
        }
        let Some(end) = rest.iter().position(|&own| own == b'>') else {
            return self.wrong("a tag without an end");
        };
        let Ok(name) = std::str::from_utf8(&rest[1..end]) else { return self.wrong("no name") };
        self.at += end + 1;
        Ok(name)
    }

    fn close(&mut self) -> Result<(), String> {
        if !self.rest().starts_with(CLOSE) {
            return self.wrong("no </>");
        }
        self.at += CLOSE.len();
        Ok(())
    }

    fn text(&mut self) -> Result<String, String> {
        let rest = self.rest();
        let Some(end) = rest.iter().position(|&own| own == b'<') else {
            return self.wrong("a text without an end");
        };
        self.at += end;
        self.close()?;
        Ok(String::from_utf8_lossy(&rest[..end]).into_owned())
    }

    fn blob(&mut self) -> Result<&'a [u8], String> {
        let found = self.rest().strip_prefix(CDATA).and_then(|rest| {
            let (length, rest) = rest.split_first_chunk::<4>()?;
            let (body, rest) = rest.split_at_checked(u32::from_le_bytes(*length) as usize)?;
            rest.starts_with(b"]").then_some(body)
        });
        let Some(body) = found else { return self.wrong("no whole CDATA") };
        self.at += CDATA.len() + 4 + body.len() + 1;
        self.close()?;
        Ok(body)
    }

    /// The axes that the file leaves out stay as they are.
    fn vector(&mut self, mut values: [f64; 4]) -> Result<[f64; 4], String> {
        loop {
            self.skip_space();
            if self.at_close() {
                self.close()?;
                return Ok(values);
            }
            let axis = self.open()?;
            let Some(at) = ["x", "y", "z", "w"].iter().position(|own| *own == axis) else {
                return self.wrong("no axis of a vector");
            };
            values[at] = number(&self.text()?, axis)?;
        }
    }

    /// Past what stands in an element, whatever it is.
    fn skip_body(&mut self) -> Result<(), String> {
        if self.rest().starts_with(CDATA) {
            return self.blob().map(drop);
        }
        let end = self.rest().iter().position(|&own| own == b'<');
        if let Some(end) = end.filter(|&end| self.rest()[end..].starts_with(b"</")) {
            self.at += end;
            return self.close();
        }
        loop {
            self.skip_space();
            if self.at_close() {
                return self.close();
            }
            self.open()?;
            self.skip_body()?;
        }
    }

    fn materials(&mut self, usual: Usual) -> Result<Vec<Material>, String> {
        let mut found = Vec::new();
        loop {
            self.skip_space();
            if self.at_close() {
                self.close()?;
                return Ok(found);
            }
            if self.open()? != "Material" {
                return self.wrong("no <Material>");
            }
            found.push(self.material(usual)?);
        }
    }

    fn material(&mut self, usual: Usual) -> Result<Material, String> {
        let mut own = usual.material();
        loop {
            self.skip_space();
            if self.at_close() {
                self.close()?;
                return Ok(own);
            }
            let name = self.open()?;
            match name {
                "cropUVWH" => own.crop = self.vector(own.crop)?,
                "ParticleCenterOffset" => {
                    let [x, y] = own.center_offset;
                    let [x, y, ..] = self.vector([x, y, 0.0, 0.0])?;
                    own.center_offset = [x, y];
                }
                _ => {
                    let before = self.at;
                    let known = match self.text() {
                        Ok(text) => own.take(name, &text)?,
                        Err(_) => false,
                    };
                    if !known {
                        self.at = before;
                        self.skip_body()?;
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const UNITS: Units = Units {
        position: 1.0 / 32767.0,
        least_extent: 1e-6,
        angle: std::f64::consts::TAU / 255.0,
        boost: BOOST,
        usual: USUAL,
        required: &[],
    };
    const USUAL: Usual =
        Usual { crop: [0.0, 0.0, 1.0, 1.0], movie_fps: -1.0, motion_multiplier: 1.0 };
    const BOOST: Boost = Boost { factor: 7.0, parts: 100.0, power: 2.2, plain: 1.0 };

    /// Only where the games are installed.
    #[test]
    fn both_exes_say_what_a_number_is_worth() {
        for name in ["Anno 1800", "Anno 117 - Pax Romana"] {
            let folder = format!("C:/Program Files (x86)/Steam/steamapps/common/{name}");
            let Ok(game) = Game::open(folder.as_ref()) else { continue };
            let own = game.effect_units().unwrap();
            let near = |one: f64, other: f64| assert!((one / other - 1.0).abs() < 1e-6, "{own:?}");
            near(own.position, UNITS.position);
            near(own.least_extent, UNITS.least_extent);
            near(own.angle, UNITS.angle);
            near(own.boost.of(14), BOOST.of(14));
            assert_eq!((own.boost.of(0), own.usual), (1.0, USUAL));
            let mut names: Vec<&str> = own.required.iter().map(|own| &own[..]).collect();
            names.sort_unstable();
            let wanted = "FrameCount FrameTime Lighting Looped Materials MaxScale P_Ends P_Materials P_Starts \
                          ParticleCount SelfOcclusion TotalTickCount";
            assert_eq!(names.join(" "), wanted, "{name}");
        }
    }

    /// Two frames, one particle in both of them.
    fn small() -> Vec<u8> {
        let mut data = b"<FrameCount>2</><FrameTime>500</><Looped>0</><ParticleCount>1</>\
            <SelfOcclusion>0</><Lighting>1</><MaxScale>2.55</><TotalTickCount>2</>\
            <Extents><x>1</><y>1</><z>1</></><Other><a>1</><b></></>\
            <Materials><Material><MovieFPS>12</><cropUVWH><z>0.5</></></></>"
            .to_vec();
        for (name, body) in [
            ("P_Starts", &[0, 0][..]),
            ("P_Ends", &[1, 0]),
            ("P_Materials", &[0]),
            ("T_Positions", &[0, 0, 0, 0, 0, 0, 0xFF, 0x7F, 0, 0, 0, 0]),
            ("T_Rotations", &[0; 6]),
            ("T_Scales", &[100; 6]),
            ("T_Colors", &[0, 0, 255, 255, 0, 0, 255, 255]),
        ] {
            data.extend(format!("<{name}>CDATA[").bytes());
            data.extend((body.len() as u32).to_le_bytes());
            data.extend(body);
            data.extend(b"]</>");
        }
        data
    }

    #[test]
    fn a_particle_goes_evenly_from_tick_to_tick() {
        let effect = Rdp::read(&small(), UNITS).unwrap();
        assert_eq!(effect.duration(), 1.0);
        assert_eq!(effect.materials[0].movie_fps, 12.0);
        assert_eq!(effect.materials[0].crop, [0.0, 0.0, 0.5, 1.0]);
        let live = effect.live(0.75); // half a frame after its first one
        assert_eq!(live.len(), 1);
        assert!((live[0].tick.place[0] - 0.5).abs() < 1e-4, "{:?}", live[0]);
        assert_eq!(live[0].tick.color, [1.0, 0.0, 0.0, 1.0]);
        assert!(effect.live(1.0).is_empty());
    }

    #[test]
    fn what_the_game_refuses_is_refused() {
        let whole = small();
        for end in 0..whole.len() {
            assert!(Rdp::read(&whole[..end], UNITS).is_err());
        }
        let text = String::from_utf8_lossy(&whole).into_owned();
        let more = text.replace("<TotalTickCount>2", "<TotalTickCount>3");
        assert!(Rdp::read(more.as_bytes(), UNITS).is_err());
    }
}
