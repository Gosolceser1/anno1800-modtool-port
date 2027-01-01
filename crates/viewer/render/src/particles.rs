//! Draws the particles of both games: the twin of app/gl_particles.py.
//!
//! An effect goes to the card once, with every tick of its simulation; the card works out where
//! each particle is. In a picture only where an effect stands, its colour and its time are sent.
//!
//! OPEN: the waves of the air.
use std::collections::HashMap;

use anno_files::bend_rules::BendRules;
use anno_files::effect_pictures::{Pictures, play_lit_sheets};
use anno_files::emitter::Afar;
use anno_files::game::Which;
use anno_files::lamp_light::Shining;
use anno_files::particle_order::{self, Sight, Straight};
use anno_files::particle_rules::{ParticleRules, Shares};
use anno_files::particle_shadow::ParticleShadow;
use anno_files::rdp::{Material, Particle, Rdp, Tick};
use anno_files::stream_rules::{MARCHING, StreamRules};
use anno_files::trail_rules::{TRAIL, TrailRules};

use crate::dds::Dds;
use crate::gl::*;
use crate::matrix::{self, Matrix, unit};
use crate::particle_lamps;
use crate::program::Program;
use crate::scene::{Settings, Value};
use crate::sun_shadow::{self, SunShadow};
use crate::textures::Textures;
use crate::trail::Trail;

const VERTEX: &str = include_str!("../shaders/particles.vert");
const FRAGMENT: &str = include_str!("../shaders/particles.frag");
const STREAMS: &str = include_str!("../shaders/streams.vert");
const BENDS: &str = include_str!("../shaders/bends.frag");
/// How many materials `u_stream` of streams.vert has room for.
const MOST_STREAMS: usize = 32;
// Of one particle: start, life, span, first tick, lateness, number.
const NUMBERS: usize = 6;
/// Seconds. OURS, a look of the shows: a flame leans a little as the wave of a blast goes by, and stays on its torch.
/// Its particles stand still all their life, so all the wind since their birth would carry it off, as it does smoke.
const STAYS_FOR: f64 = 0.0015;
const TICK_ROW: usize = 1024; // texels in a row of the table of the ticks, as in particles.vert
const TICK_TEXELS: usize = 4;
const MOST_ROWS: usize = 16384;
const POINT_BY_LEVEL: i32 = 0x2700; // GL_NEAREST_MIPMAP_NEAREST
/// The slots of the pictures: none that the scene has something in while it is drawn.
const TICKS: u32 = 50;
const PICTURE: u32 = 51;
const NORMAL: u32 = 52;
const BEHIND: u32 = 53;
const DUST: u32 = 54;
const PLACES: u32 = 55;
const SCENE: u32 = 61;
/// The maps of Anno 117: the setting, the slot, its bit in u_maps.
const MAPS: [(&str, u32, i32); 5] = [
    ("u_albedo_ramp", 56, 1),
    ("u_emissive_ramp", 57, 2),
    ("u_rtbk", 58, 4),
    ("u_lbtf", 59, 4),
    ("u_motion", 60, 8),
];

/// Where an effect is in one picture.
#[derive(Clone, Copy, Debug)]
pub struct Stands {
    /// The number that `Particles::add` gave it.
    pub effect: usize,
    /// Column by column.
    pub matrix: Matrix,
    pub tint: [f64; 4],
    /// Of the effect's own time.
    pub seconds: f64,
    /// It thins out before what is behind it.
    pub soft: bool,
    /// Anno 117: it has fewer particles from far away. None: always all of them.
    pub afar: Option<Afar>,
    pub how: How,
}

/// What an entry says beside that about its light and its depth.
#[derive(Clone, Copy, Debug)]
pub struct How {
    /// How much faster than its file says its time runs.
    pub speed: f64,
    /// Metres nearer to the camera.
    pub pull: f64,
    /// How bright its glow is (EmissiveIntensity).
    pub glow: f64,
    /// What the wind carries it by, x and z: times its frames and the square of its age's share.
    pub wind: [f64; 2],
    /// It is as bright on the screen in any light.
    pub ignores_exposure: bool,
    /// Anno 1800: it gets darker at night.
    pub darkens: bool,
    /// Anno 117: `ParticleRules::fade`, for its materials with DistanceFade.
    pub fade: Option<[f64; 4]>,
    /// It leaves its particles behind: the number of its `Trail` in what `Particles::follow` got.
    pub left: Option<usize>,
    /// A blast carries it off: `Seen::waves`.
    pub is_blown: bool,
    /// The shadow of the sun falls on it: `Seen::shadow`.
    pub takes_shadow: bool,
    /// A bit for each frame of its run: what is born there is to be seen.
    pub marks: [u32; 8],
}

impl Default for How {
    fn default() -> Self {
        Self {
            speed: 1.0,
            wind: [0.0; 2],
            pull: 0.0,
            glow: 1.0,
            ignores_exposure: false,
            fade: None,
            darkens: false,
            left: None,
            is_blown: true,
            takes_shadow: false,
            marks: [u32::MAX; 8],
        }
    }
}

/// What all of them share in one picture.
pub struct Seen<'a> {
    pub projection: &'a Matrix,
    pub view: &'a Matrix,
    /// The light of the sky and of the sun, and the way to it; None: that of a studio, in which
    /// nothing has a darker side.
    pub light: Option<[[f32; 3]; 3]>,
    /// The depth of the scene and how soon a particle thins out before it: a share of its width,
    /// metres at most. None: they are cut off by the walls.
    pub behind: Option<(u32, [f32; 2])>,
    /// The dust as the sun sees it (dust_shade.rs): its texture, and the way there from the world.
    pub dust: Option<(u32, Matrix)>,
    /// `GameLight::night_sprites`.
    pub night: Option<[f64; 2]>,
    /// Anno 117: how bright what glows is (`GameLight::night_glow`, cNightGlowBrightness).
    pub night_glow: f64,
    /// How far the eye brightens the picture.
    pub bright: f64,
    /// The target holds colours as a screen has them, not light.
    pub stored: bool,
    /// Anno 117: the lamps that shine, and how large one is itself: a share of
    /// its reach, and for a spot light at least so much.
    pub lamps: Option<([f64; 2], Vec<Shining>)>,
    /// The blasts that are on their way: x, z, seconds, strength; the size of what they come from.
    pub waves: (&'a [[f64; 4]], f64),
    pub shadow: Option<(SunShadow<'a>, ParticleShadow)>,
}

impl<'a> Seen<'a> {
    /// All that `Particles::bend` asks for: what bends the scene has no light of its own.
    pub fn bending(
        (projection, view): (&'a Matrix, &'a Matrix),
        behind: Option<(u32, [f32; 2])>,
        waves: (&'a [[f64; 4]], f64),
    ) -> Self {
        Self {
            projection,
            view,
            light: None,
            behind,
            dust: None,
            night: None,
            night_glow: 1.0,
            bright: 1.0,
            stored: false,
            lamps: None,
            waves,
            shadow: None,
        }
    }
}

/// What draws a part: its number in `Particles::programs`.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Plain,
    Stream,
    Bends,
    /// Its light map moves each pixel in depth (DepthScale of Anno 117).
    Moves,
}

/// One material of an effect.
struct Part {
    kind: Kind,
    /// A ribbon along the places where its owner was.
    trails: bool,
    /// Of one particle.
    corners: i32,
    array: u32,
    buffer: u32,
    many: i32,
    additive: bool,
    /// It fades with the distance (DistanceFade).
    fades: bool,
    /// It has a side that the sun shines on.
    is_shaded: bool,
    /// ComplexLighting: every lamp lights it.
    all_lamps: bool,
    order: i64,
    /// None: they are drawn as they stand in the file.
    sorted: Option<Sorted>,
    textures: Vec<(u32, u32)>,
    settings: Settings,
    /// The size of a texel of its picture.
    texel: [f64; 2],
}

/// The particles of a part that are drawn the deepest first.
struct Sorted {
    /// Their numbers as the card has them, in the order of the file.
    records: Vec<f32>,
    ways: Vec<Straight>,
}

/// A `Trail` on the card.
#[derive(Default)]
struct Left {
    texture: u32,
    changes: u64,
    side: f64,
    shift: [f64; 3],
}

struct Effect {
    rdp: Rdp,
    ticks: u32,
    parts: Vec<Part>,
    /// The wind of a blast does not carry it off.
    stays: bool,
}

/// Whether an effect that takes no light stays where it is: nine tenths of its particles never go farther than they are
/// large. OURS, for the shows alone. Counted 2026-12-28 in both games: the torches, most small fires, decals and what
/// marks a place do; smoke, sparks and falling water do not.
fn stays(particles: &[Particle], ticks: &[Tick]) -> bool {
    let goes = |own: &&Particle| {
        let all = ticks.get(own.first_tick..own.first_tick + own.span.max(1)).unwrap_or_default();
        let Some(from) = all.first() else { return true };
        let far = |own: &Tick| {
            (0..3).map(|at| (own.place[at] - from.place[at]).powi(2)).sum::<f64>().sqrt()
        };
        let far = all.iter().map(far).fold(0.0, f64::max);
        far > all.iter().map(|own| own.scale[0].abs().max(own.scale[1].abs())).fold(0.0, f64::max)
    };
    !particles.is_empty() && 10 * particles.iter().filter(goes).count() <= particles.len()
}

pub struct Particles {
    which: Which,
    /// By `Kind`; None: its numbers were not given.
    programs: [Option<Program>; 4],
    streams: Option<StreamRules>,
    has_trails: bool,
    /// What `follows` gave: the same for all programs.
    numbers: Settings,
    textures: Textures,
    /// Those of `ahead`, and how large each is.
    ahead: HashMap<String, (u32, [f64; 2])>,
    effects: Vec<Effect>,
    left: Vec<Left>,
    /// Those of all `Sorted` in the order of this picture, one effect behind the other: (vertex array, buffer).
    in_order: (u32, u32),
}

fn int(name: &str, value: i32) -> (String, Value) {
    (name.into(), Value::Ints(1, vec![value]))
}

fn floats<const N: usize>(name: &str, own: [f64; N]) -> (String, Value) {
    (name.into(), Value::Floats(N as u8, own.map(|value| value as f32).to_vec()))
}

/// The shader *text* with what belongs to that game behind its first line.
fn source(text: &str, which: Which) -> String {
    let own = match which {
        Which::Anno1800 => "",
        Which::Anno117 => "#define GAME_117 1\n",
    };
    let (first, rest) = text.split_once('\n').unwrap_or((text, ""));
    format!("{first}\n{own}{rest}")
}

/// The pixels of a ribbon: its picture goes along it again and again.
/// Water falls into the ground, and in the games the terrain hides that part. There is none here:
/// from above nothing of a ribbon is seen that is lower than the place of the object.
fn along_a_ribbon() -> Result<String, String> {
    let mut text = FRAGMENT.to_owned();
    for (old, new) in [
        ("in vec2 v_uv;", "in vec2 v_line;\nflat in vec4 v_crop;\nvec2 v_uv;"),
        ("in vec3 v_next;", "vec3 v_next;"),
        ("in vec3 v_tangent;", "vec3 v_tangent;"),
        ("in vec3 v_bitangent;", "vec3 v_bitangent;"),
        (
            "void main() {",
            "uniform vec3 u_eye;\nvoid main() {\n    \
             if (v_world.y < 0.0 && u_eye.y > 0.0) discard;\n    v_uv = v_crop.xy + vec2(v_line.x - floor(v_line.x), v_line.y) * \
             v_crop.zw;\n    v_next = vec3(0.0);",
        ),
    ] {
        if !text.contains(old) {
            return Err(format!("particles.frag has no {old:?}"));
        }
        text = text.replace(old, new);
    }
    Ok(text)
}

/// Its light map moves each pixel in depth (Anno 117). A program apart from the others: the card can
/// no longer sort out beforehand what is hidden.
pub fn moves(gl: &Gl) -> Result<Program, String> {
    let first = "in vec2 v_uv;";
    let text = FRAGMENT.replacen(first, &format!("#define MOVES_DEPTH 1\n{first}"), 1);
    program(gl, VERTEX, &text, Which::Anno117)
}

fn program(gl: &Gl, vertex: &str, fragment: &str, which: Which) -> Result<Program, String> {
    let mut program =
        Program::new(gl, &source(vertex, which), &source(&sun_shadow::within(fragment), which))?;
    for (name, unit) in [
        ("u_ticks", TICKS),
        ("u_tex", PICTURE),
        ("u_normal_map", NORMAL),
        ("u_behind", BEHIND),
        ("u_dust_map", DUST),
        ("u_places", PLACES),
        ("u_scene", SCENE),
    ]
    .into_iter()
    .chain(MAPS.map(|(name, unit, _)| (name, unit)))
    {
        program.set_one(gl, name, &Value::Ints(1, vec![unit as i32]));
    }
    Ok(program)
}

impl Particles {
    pub fn new(gl: &Gl, which: Which) -> Result<Self, String> {
        let programs = [Some(program(gl, VERTEX, FRAGMENT, which)?), None, None, None];
        let (textures, effects) = (Textures::new(gl, None), Vec::new());
        Ok(Self {
            which,
            programs,
            streams: None,
            has_trails: false,
            numbers: numbers(None, None),
            textures,
            ahead: HashMap::new(),
            effects,
            left: Vec::new(),
            in_order: records(gl, &[]),
        })
    }

    /// The light falls on them as those *rules* of the game say. Without it nothing is drawn.
    pub fn follows(&mut self, gl: &Gl, rules: &ParticleRules) {
        self.numbers = numbers(rules.least_alpha, rules.shares);
        for own in self.programs.iter_mut().flatten() {
            own.set(gl, &self.numbers);
        }
    }

    /// What is added from now on may have streams, trails too, and may bend the scene.
    pub fn learn(
        &mut self,
        gl: &Gl,
        (streams, trails): (Option<StreamRules>, Option<TrailRules>),
        bends: Option<BendRules>,
    ) -> Result<(), String> {
        if let Some(own) = streams {
            let mut program = program(gl, STREAMS, &along_a_ribbon()?, self.which)?;
            program.set(
                gl,
                &vec![
                    int("u_pieces", own.pieces as i32),
                    floats("u_brightest", [own.brightest]),
                    floats("u_bend", [own.bend]),
                ],
            );
            if let Some(own) = trails {
                program.set(
                    gl,
                    &vec![
                        floats("u_late", [own.late]),
                        floats("u_tail", own.tail),
                        floats("u_contrast", own.contrast),
                        floats("u_along", own.along),
                        floats("u_dark", [own.dark]),
                    ],
                );
            }
            program.set(gl, &self.numbers);
            self.has_trails = trails.is_some();
            self.programs[Kind::Stream as usize] = Some(program);
            self.streams = streams;
        }
        if let Some(own) = bends {
            let mut program = program(gl, VERTEX, BENDS, self.which)?;
            program.set(
                gl,
                &vec![
                    floats("u_direction", [own.direction[0], -own.direction[1]]),
                    floats("u_strength", [own.strength]),
                    floats("u_far_strength", [own.far_strength]),
                    floats("u_far_distance", [own.far]),
                    floats("u_alpha_power", [own.power]),
                    floats("u_alpha_clip", [own.least]),
                ],
            );
            program.set(gl, &self.numbers);
            self.programs[Kind::Bends as usize] = Some(program);
        }
        Ok(())
    }

    /// Bring an effect to the card; its number for `Stands`. *cells*: the columns, rows and count
    /// of its flipbooks where the cfg says them (SubImageSize); *pictures*: those of its materials
    /// (`effect_pictures`); *read* gives a shipped file. What cannot be drawn goes to *left_out*.
    pub fn add(
        &mut self,
        gl: &Gl,
        mut rdp: Rdp,
        cells: Option<[u32; 3]>,
        pictures: &[Option<Pictures>],
        read: impl Fn(&str) -> Option<Vec<u8>>,
        left_out: &mut Vec<String>,
    ) -> Result<usize, String> {
        if self.which == Which::Anno117 {
            play_lit_sheets(&mut rdp);
        }
        let ticks = ticks(gl, &rdp)?;
        let mut parts = Vec::new();
        for (number, material) in rdp.materials.iter().enumerate() {
            let kind = match material.line_type {
                0 if material.draws_colour() => Kind::Plain,
                0 if material.bends_scene() => Kind::Bends,
                MARCHING if material.draws_colour() && number < MOST_STREAMS => Kind::Stream,
                TRAIL if material.draws_colour() && number < MOST_STREAMS && self.has_trails => {
                    Kind::Stream
                }
                0 | MARCHING => {
                    left_out.push(format!("material {number}: it goes into the water"));
                    continue;
                }
                _ => {
                    left_out.push(format!("material {number}: no numbers for a trail"));
                    continue;
                }
            };
            if self.programs[kind as usize].is_none() {
                left_out.push(format!("material {number}: no numbers for {kind:?}"));
                continue;
            }
            let Some(Some(of_it)) = pictures.get(number) else {
                left_out.push(format!("material {number}: its picture is not there"));
                continue;
            };
            let own: Vec<f32> = (rdp.particles.iter().enumerate())
                .filter(|(_, particle)| particle.material == number)
                .flat_map(|(at, own)| {
                    let [starts, life, span, first] =
                        [own.starts, own.life, own.span, own.first_tick].map(|own| own as f32);
                    [starts, life, span, first, own.late as f32, at as f32]
                })
                .collect();
            if own.is_empty() {
                continue;
            }
            match self.part(gl, material, of_it, cells, &read) {
                Ok(mut part) => {
                    (part.array, part.buffer) = records(gl, &own);
                    part.many = (own.len() / NUMBERS) as i32;
                    part.sorted = particle_order::straight(&rdp, number)
                        .map(|ways| Sorted { records: own, ways });
                    if kind != Kind::Plain {
                        part.kind = kind; // else `part` knows it better
                    }
                    part.trails = material.line_type == TRAIL;
                    if let (Kind::Stream, Some(own)) = (kind, self.streams) {
                        part.corners = 6 * own.pieces as i32;
                        part.settings.extend([
                            int("u_bumped", 0),
                            int("u_trail", part.trails.into()),
                            ("u_stream".into(), Value::Floats(4, table(&rdp, own.step, &part))),
                        ]);
                    }
                    parts.push(part);
                }
                Err(why) => left_out.push(format!("material {number}: {why}")),
            }
        }
        let stays = !rdp.lighting && stays(&rdp.particles, &rdp.ticks);
        self.effects.push(Effect { rdp, ticks, parts, stays });
        Ok(self.effects.len() - 1)
    }

    /// Bring a picture ahead of the effects that need it, for those that come while others are
    /// drawn: the card fetches it by itself. What `add` gets until `has_all` takes it from here.
    pub fn ahead(&mut self, gl: &Gl, path: &str, file: &[u8]) {
        if self.ahead.contains_key(path) {
            return;
        }
        self.textures.fetches = true;
        // What cannot be read is told by `add`.
        if let Ok(own) = self.brought(gl, path, file) {
            self.ahead.insert(path.to_owned(), own);
        }
        self.textures.fetches = false;
    }

    /// All effects that `ahead` was for are there.
    pub fn has_all(&mut self) {
        self.ahead.clear();
    }

    fn picture(
        &mut self,
        gl: &Gl,
        path: &str,
        read: &impl Fn(&str) -> Option<Vec<u8>>,
    ) -> Result<(u32, [f64; 2]), String> {
        if let Some(&own) = self.ahead.get(path) {
            gl.glBindTexture(TEXTURE_2D, own.0); // who asked sets more of it
            return Ok(own);
        }
        let file = read(path).ok_or_else(|| format!("no picture {path}"))?;
        self.brought(gl, path, &file)
    }

    fn brought(&mut self, gl: &Gl, path: &str, file: &[u8]) -> Result<(u32, [f64; 2]), String> {
        let texture = self.textures.shipped(gl, file);
        let texture = texture.ok_or_else(|| format!("{path} is of no kind that is known"))?;
        // Neighbours in a sheet must not run over its edge.
        gl.glTexParameteri(TEXTURE_2D, WRAP_S, CLAMP_TO_EDGE);
        gl.glTexParameteri(TEXTURE_2D, WRAP_T, CLAMP_TO_EDGE);
        let size = Dds::read(file).and_then(|own| own.levels.first().map(|own| (own.0, own.1)));
        let (across, down) = size.unwrap_or((1, 1));
        Ok((texture, [f64::from(across), f64::from(down)]))
    }

    fn part(
        &mut self,
        gl: &Gl,
        own: &Material,
        pictures: &Pictures,
        cells: Option<[u32; 3]>,
        read: &impl Fn(&str) -> Option<Vec<u8>>,
    ) -> Result<Part, String> {
        let (texture, sheet) = self.picture(gl, &pictures.color, read)?;
        let mut textures = vec![(PICTURE, texture)];
        if let Some(path) = &pictures.normal {
            textures.push((NORMAL, self.picture(gl, path, read)?.0));
        }
        let light = |side: usize| pictures.light.as_ref().map(|own| &own[side]);
        let named = [
            pictures.albedo_ramp.as_ref(),
            pictures.emissive_ramp.as_ref(),
            light(0),
            light(1),
            pictures.motion.as_ref(),
        ];
        let mut maps = 0;
        for ((_, unit, bit), path) in MAPS.into_iter().zip(named) {
            let Some(path) = path else { continue };
            let map = self.picture(gl, path, read)?.0;
            textures.push((unit, map));
            maps |= bit;
            if bit <= 2 {
                // A ramp is read as it is, not blended.
                gl.glTexParameteri(TEXTURE_2D, TEXTURE_MIN_FILTER, POINT_BY_LEVEL);
                gl.glTexParameteri(TEXTURE_2D, TEXTURE_MAG_FILTER, NEAREST);
            } else if bit == 8 {
                gl.glTexParameteri(TEXTURE_2D, WRAP_S, REPEAT);
                gl.glTexParameteri(TEXTURE_2D, WRAP_T, REPEAT);
            }
        }
        // Without a word in the cfg: square pictures in one row.
        let grid = cells.map(|own| own.map(f64::from)).unwrap_or_else(|| {
            let count = (sheet[0] / sheet[1]).floor().max(1.0);
            [count, 1.0, count]
        });
        let texel = sheet.map(|side| 1.0 / side);
        // What bends the scene shows no film (particle.fx psRefractive).
        let plays = !own.movie_tex_path.is_empty() && !own.bends_scene();
        let speed = own.movie_fps;
        let movie = match plays && speed >= 0.0 && grid[2] > 0.0 {
            false => 0,
            true if speed > 0.0 => 1,
            true => 2,
        };
        let [left, top, wide, high] = own.crop;
        let crop = if speed == -1.0 {
            [left + texel[0], top + texel[1], wide - 2.0 * texel[0], high - 2.0 * texel[1]]
        } else {
            own.crop
        };
        let is_117 = self.which == Which::Anno117;
        let aligned = match own.view_aligned {
            own @ 0..=1 => own,
            2 if is_117 => 2, // upright
            _ => 1,
        };
        let settings = vec![
            int("u_additive", own.additive.into()),
            int("u_aligned", aligned as i32),
            int("u_edge_fade", (!(is_117 && own.disable_view_angle_fade)).into()),
            int("u_movie", movie),
            int("u_bumped", pictures.normal.is_some().into()),
            int("u_maps", maps),
            floats("u_offset", own.center_offset),
            floats("u_boost", [own.boost()]),
            floats("u_crop", crop),
            floats("u_fps", [speed.max(0.0)]),
            floats("u_grid", if movie == 0 { [1.0; 3] } else { grid }),
            floats("u_texel", texel),
            floats("u_motion_by", [own.motion_multiplier]),
            floats("u_depth_scale", [own.depth_scale]),
        ];
        let (additive, order) = (own.additive, own.order);
        // A flipbook with light maps, and a scale that is not 0 (0x142552ac1, 0x1425a46b9).
        let is_moved = is_117 && own.depth_scale != 0.0 && movie != 0 && maps & 4 != 0;
        let kind = if is_moved { Kind::Moves } else { Kind::Plain };
        if is_moved && self.programs[kind as usize].is_none() {
            let mut own = moves(gl)?;
            own.set(gl, &self.numbers);
            self.programs[kind as usize] = Some(own);
        }
        let (corners, texel) = (6, texel);
        Ok(Part {
            kind,
            trails: false,
            corners,
            texel,
            array: 0,
            buffer: 0,
            many: 0,
            additive,
            fades: own.distance_fade,
            is_shaded: !additive && own.draws_colour() && !own.bends_scene(),
            all_lamps: own.complex_light,
            order,
            sorted: None,
            textures,
            settings,
        })
    }

    /// Bring the ways of those that leave their particles behind to the card.
    pub fn follow(&mut self, gl: &Gl, trails: &[Trail]) {
        self.left.resize_with(self.left.len().max(trails.len()), Left::default);
        for (left, own) in self.left.iter_mut().zip(trails) {
            (left.side, left.shift) = (own.side, own.shift);
            if left.texture != 0 && left.changes == own.changes {
                continue;
            }
            left.changes = own.changes;
            let (texels, wide) = (own.texels(), own.places.len() as i32);
            if left.texture == 0 {
                gl.makes_texture(&mut left.texture);
            }
            bind(gl, PLACES, left.texture);
            gl.glTexParameteri(TEXTURE_2D, TEXTURE_MIN_FILTER, NEAREST);
            gl.glTexParameteri(TEXTURE_2D, TEXTURE_MAG_FILTER, NEAREST);
            gl.takes_flat(TEXTURE_2D, 0, RGBA32F, [wide, 2], (RGBA, FLOAT), &texels);
            gl.glActiveTexture(TEXTURE0);
        }
    }

    /// Draw them into what is bound, over the scene that is in it: the effects that stand far away
    /// first (Anno 1800: 0x141e1dd70, Anno 117: 0x14269aff0), the materials of each by their `Order`
    /// (Anno 117: 0x142686370). *copy*: for those that bend the scene, a texture (`bend`); None:
    /// they are drawn already. How many parts were drawn.
    pub fn draw(&mut self, gl: &Gl, seen: &Seen, all: &[Stands], copy: Option<u32>) -> usize {
        self.go(gl, seen, all, copy, |kind| kind != Kind::Bends || copy.is_some())
    }

    /// Whether the scene is bent as soon as all that is solid is there. Anno 117 does it before
    /// what is seen through ("Refractive Particles", registered at 0x1422adb01 between "Render
    /// Inland Waters" and "Transparent Models"), Anno 1800 among its smoke: what bends has only
    /// another shader there (0x141edfe1c), in "Particles After Transparent".
    pub fn bends_first(&self) -> bool {
        self.which == Which::Anno117
    }

    /// Whether some of them bend the scene.
    pub fn bends(&self, all: &[Stands]) -> bool {
        let of = |own: &Stands| self.effects.get(own.effect);
        all.iter().filter_map(of).flat_map(|own| &own.parts).any(|own| own.kind == Kind::Bends)
    }

    /// Bend the scene that is bound, nothing else. *copy*: the scene when all that is solid was
    /// there ("Copy Default" in both games), without water and what is seen through.
    pub fn bend(&mut self, gl: &Gl, seen: &Seen, all: &[Stands], copy: u32) -> usize {
        self.go(gl, seen, all, Some(copy), |kind| kind == Kind::Bends)
    }

    fn go(
        &mut self,
        gl: &Gl,
        seen: &Seen,
        all: &[Stands],
        copy: Option<u32>,
        wants: impl Fn(Kind) -> bool,
    ) -> usize {
        let mut order: Vec<(&Stands, f64, &Effect, &Part, f64)> = Vec::new();
        for own in all {
            let Some(effect) = self.effects.get(own.effect) else { continue };
            let Some(frame) = effect.rdp.frame_at(own.seconds) else { continue };
            let (view, at) = (seen.view, &own.matrix[12..15]);
            let depth = view[2] * at[0] + view[6] * at[1] + view[10] * at[2] + view[14];
            let has_way = own.how.left.is_some_and(|at| at < self.left.len());
            let wanted = |own: &&Part| wants(own.kind) && (has_way || !own.trails);
            order.extend(
                effect.parts.iter().filter(wanted).map(|part| (own, frame, effect, part, depth)),
            );
        }
        if order.is_empty() {
            return 0;
        }
        order.sort_by(|a, b| {
            let entry = |own: &Stands| std::ptr::from_ref(own); // they stand in one list
            let far = a.4.total_cmp(&b.4).then(entry(a.0).cmp(&entry(b.0)));
            far.then(a.3.order.cmp(&b.3.order))
        });
        gl.glEnable(DEPTH_TEST);
        gl.glDepthFunc(LESS);
        gl.glDepthMask(0);
        gl.glEnable(BLEND);
        gl.glDisable(CULL_FACE);
        if let Some(copy) = copy {
            bind(gl, SCENE, copy);
        }
        // The same effect stands there many times, each time in another order: all go to the card at once.
        let mut numbers: Vec<f32> = Vec::new();
        let one = |&(own, frame, effect, part, _): &(&Stands, f64, &Effect, &Part, f64)| {
            let first = numbers.len() / NUMBERS;
            let sorted = part.sorted.as_ref()?;
            sorted.puts(&mut numbers, (own, frame, &effect.rdp), seen.view);
            Some(first as u32)
        };
        let firsts: Vec<Option<u32>> = order.iter().map(one).collect();
        if !numbers.is_empty() {
            gl.glBindBuffer(ARRAY_BUFFER, self.in_order.1);
            gl.fills_buffer(ARRAY_BUFFER, &numbers, STREAM_DRAW);
        }
        let mut into = Into::now(gl);
        let shared = shared(seen);
        if let Some((depth, _)) = seen.behind {
            bind(gl, BEHIND, depth);
        }
        if let Some((map, _)) = &seen.dust {
            bind(gl, DUST, *map);
        }
        sun_shadow::bind(gl, seen.shadow.as_ref().map(|own| &own.0));
        let (mut adds, mut last, mut before) = (None, None, None);
        for (&(own, frame, effect, part, _), first) in order.iter().zip(firsts) {
            let Some(program) = &mut self.programs[part.kind as usize] else { continue };
            let bends = part.kind == Kind::Bends;
            if last != Some(part.kind) {
                (last, before) = (Some(part.kind), None);
                into.takes(gl, bends);
                gl.glUseProgram(program.id);
                program.set(gl, &shared);
                if let Some((_, matrix)) = &seen.dust {
                    let own = matrix.map(|value| value as f32).to_vec();
                    program.set_one(gl, "u_dust_from_world", &Value::Matrices4(own));
                }
                program.set(gl, &waves(seen.waves.0, seen.waves.1, 1.0));
                program.set(gl, &shadowed(seen.shadow.as_ref()));
            }
            if bends {
                let left = ONE_MINUS_SRC1_ALPHA;
                adds = None;
                gl.glBlendFuncSeparate(ONE, left, ONE, left);
            } else if adds != Some(part.additive) {
                adds = Some(part.additive);
                // What adds light leaves how much is covered as it is.
                let [color, from, onto] = match part.additive {
                    true => [ONE, NONE, ONE],
                    false => [ONE_MINUS_SRC_ALPHA, ONE, ONE_MINUS_SRC_ALPHA],
                };
                gl.glBlendFuncSeparate(SRC_ALPHA, color, from, onto);
            }
            if before != Some(std::ptr::from_ref(part)) {
                before = Some(std::ptr::from_ref(part));
                program.set(gl, &part.settings);
                bind(gl, TICKS, effect.ticks);
                part.textures.iter().for_each(|&(unit, texture)| bind(gl, unit, texture));
                let array = if first.is_some() { self.in_order.0 } else { part.array };
                gl.glBindVertexArray(array);
            }
            places(program, gl, (own, frame, effect, part), seen);
            let many = if own.how.is_blown { seen.waves.0.len() as i32 } else { 0 };
            let takes = own.how.takes_shadow && part.is_shaded && seen.shadow.is_some();
            program.set_ints(gl, "u_shadowed", &[takes.into()]);
            program.set_ints(gl, "u_wave_count", &[many]);
            program.set_ints(gl, "u_marks", &own.how.marks.map(|own| own as i32));
            let left = own.how.left.and_then(|at| self.left.get(at));
            program.set_ints(gl, "u_born", &[left.is_some().into()]);
            if let Some(left) = left {
                let shift = left.shift.map(|own| own as f32).to_vec();
                program.set_one(gl, "u_side", &Value::Floats(1, vec![left.side as f32]));
                program.set_one(gl, "u_shift", &Value::Floats(3, shift));
                bind(gl, PLACES, left.texture);
            }
            let (corners, many, first) = (part.corners, part.many, first.unwrap_or(0));
            // SAFETY: the context is current on this thread (`Gl::load`); the corners come from
            // their numbers in the shader, and the buffer has the records of *many* particles from
            // *first* on.
            unsafe { (gl.glDrawArraysInstancedBaseInstance)(TRIANGLES, 0, corners, many, first) };
        }
        into.takes(gl, false);
        gl.glActiveTexture(TEXTURE0);
        gl.glBindVertexArray(0);
        gl.glDepthMask(1);
        gl.glDisable(BLEND);
        order.len()
    }

    pub fn forget(&mut self, gl: &Gl) {
        self.textures.forget(gl);
        let (array, buffer) = std::mem::take(&mut self.in_order); // 0 is none, and may be given back
        gl.deletes_array(array);
        gl.deletes_buffer(buffer);
        for own in self.left.drain(..) {
            gl.deletes_texture(own.texture);
        }
        for effect in self.effects.drain(..) {
            gl.deletes_texture(effect.ticks);
            for part in &effect.parts {
                gl.deletes_array(part.array);
                gl.deletes_buffer(part.buffer);
            }
        }
    }
}

/// The pictures of the target. What bends the scene gives two colours for the first one, and with
/// those the card takes no second picture.
struct Into {
    second: u32,
    is_alone: bool,
}

impl Into {
    fn now(gl: &Gl) -> Self {
        const SECOND: u32 = 0x8826; // GL_DRAW_BUFFER1
        let mut second = 0;
        // SAFETY: the context is current on this thread (`Gl::load`); the driver writes one number.
        unsafe { (gl.glGetIntegerv)(SECOND, &mut second) };
        Self { second: second as u32, is_alone: false }
    }

    /// Draw into the first picture *alone*, or into all that it had.
    fn takes(&mut self, gl: &Gl, alone: bool) {
        const FIRST: u32 = 0x8CE0; // GL_COLOR_ATTACHMENT0
        if self.second != 0 && self.is_alone != alone {
            self.is_alone = alone;
            let many = if alone { 1 } else { 2 };
            gl.draws_into(&[FIRST, self.second][..many]);
        }
    }
}

/// The *blasts* around something of that *size*, for the shaders; *side*: -1 where their x is
/// the other way round.
pub fn waves(blasts: &[[f64; 4]], size: f64, side: f64) -> Settings {
    let mut rows: Vec<f32> =
        blasts.iter().flat_map(|&[x, z, a, b]| [side * x, z, a, b]).map(|own| own as f32).collect();
    rows.resize(16, 0.0); // the shaders have room for four
    vec![
        ("u_wave_count".into(), Value::Ints(1, vec![blasts.len().min(4) as i32])),
        ("u_waves".into(), Value::Floats(4, rows)),
        ("u_wave_size".into(), Value::Floats(1, vec![size as f32])),
        ("u_wave_side".into(), Value::Floats(1, vec![side as f32])),
    ]
}

/// Without *shares* no pixel is let through.
fn numbers(least_alpha: Option<f64>, shares: Option<Shares>) -> Settings {
    let clear = shares.map_or(f64::from(f32::MAX), |own| own.clear);
    let mut found =
        vec![floats("u_least_alpha", [least_alpha.unwrap_or(0.0)]), floats("u_clear", [clear])];
    if let Some(own) = shares {
        found.extend([
            floats("u_shares", [own.ambient, own.diffuse]),
            floats("u_falls", [own.falls]),
            floats("u_round", [own.round]),
            floats("u_occludes", [own.occludes]),
            floats("u_sun_share", [own.sun]),
            floats("u_least_glow", [own.least_glow]),
            floats("u_gamma", [own.gamma]),
            floats("u_ramp_level", [own.ramp_level]),
            floats("u_least_way", [own.least_way]),
        ]);
    }
    found
}

/// The settings of the scene's shadow, asked as often and as widely as the game does for particles.
fn shadowed(own: Option<&(SunShadow, ParticleShadow)>) -> Settings {
    let mut found = sun_shadow::settings(own.map(|own| &own.0));
    if let Some((_, rules)) = own {
        found.extend([
            floats("u_shadow_influence", [rules.influence]),
            floats("u_shadow_radius", [rules.radius]),
            int("u_shadow_samples", rules.samples as i32),
        ]);
    }
    found
}

impl Sorted {
    /// Put the particles behind those that are in *all*, in the order of this picture.
    fn puts(&self, all: &mut Vec<f32>, (own, frame, rdp): (&Stands, f64, &Rdp), view: &Matrix) {
        // Of no size at all: nothing of it is seen.
        let Some(sight) = sight(own, view) else { return all.extend(&self.records) };
        let frames = rdp.frame_count as f64;
        let order = particle_order::deepest_first(&self.ways, frame / frames, frames, &sight);
        for at in order {
            all.extend(&self.records[at as usize * NUMBERS..][..NUMBERS]);
        }
    }
}

/// The camera and the wind in the space of an effect.
fn sight(own: &Stands, view: &Matrix) -> Option<Sight> {
    let into = matrix::back(&own.matrix)?;
    let place = |[x, y, z]: [f64; 3]| {
        [0, 1, 2].map(|row| into[row] * x + into[4 + row] * y + into[8 + row] * z + into[12 + row])
    };
    let [x, z] = own.how.wind;
    let carried = x.hypot(z);
    let way = if carried > 0.0 { [x / carried, 0.0, z / carried] } else { [0.0; 3] };
    Some(Sight {
        eye: place(eye(view)),
        ahead: place([-view[2], -view[6], -view[10]]),
        wind: place(way),
        carried,
    })
}

/// Where the camera is.
fn eye(view: &Matrix) -> [f64; 3] {
    std::array::from_fn(|axis| {
        -(0..3).map(|row| view[4 * axis + row] * view[12 + row]).sum::<f64>()
    })
}

/// What is left of something at that *distance*: RemapClamp of particle_bindless.fx, 901 to 907 of Anno 117.
fn left_at(distance: f64, [near, far, here, there]: [f64; 4]) -> f64 {
    here + (there - here) * ((distance - near) / (far - near)).clamp(0.0, 1.0)
}

fn shared(seen: &Seen) -> Settings {
    let (projection, view) = (seen.projection, seen.view);
    let [right, up] = [0, 1].map(|row| [view[row], view[4 + row], view[8 + row]]);
    let facing = crate::matrix::cross(right, up);
    let eye = eye(view);
    let [ambient, diffuse, sun] = seen.light.unwrap_or([[1.0; 3], [1.0; 3], [0.0, 1.0, 0.0]]);
    let matrix = |own: &Matrix| Value::Matrices4(own.map(|value| value as f32).to_vec());
    let color = |own: [f32; 3]| Value::Floats(3, own.to_vec());
    let edge = seen.behind.map_or([0.0; 2], |own| own.1);
    vec![
        ("u_proj".into(), matrix(projection)),
        ("u_view".into(), matrix(view)),
        floats("u_right", right),
        floats("u_up", up),
        floats("u_facing", unit(facing)),
        floats("u_eye", eye),
        ("u_ambient".into(), color(ambient)),
        ("u_diffuse".into(), color(diffuse)),
        ("u_sun".into(), color(sun)),
        int("u_dust_shades", seen.dust.is_some().into()),
        int("u_stored", seen.stored.into()),
        ("u_soft_edge".into(), Value::Floats(2, edge.to_vec())),
        floats("u_behind_step", [1.0]),
        floats("u_from_depth", [10, 14, 11, 15].map(|at| projection[at])),
        floats("u_night_glow", [seen.night_glow]),
    ]
}

fn give<const N: usize>(program: &mut Program, gl: &Gl, name: &str, own: [f64; N]) {
    program.set_floats(gl, name, N as u8, &own.map(|own| own as f32));
}

/// Tell the program of this *part* where its effect stands and what is of this one alone.
fn places(
    program: &mut Program,
    gl: &Gl,
    (own, frame, effect, part): (&Stands, f64, &Effect, &Part),
    seen: &Seen,
) {
    let (rdp, lit) = (&effect.rdp, seen.light.is_some());
    let long = |column: usize| {
        own.matrix[column..column + 3].iter().map(|value| value * value).sum::<f64>().sqrt()
    };
    let is_bright = own.how.ignores_exposure && seen.bright > 0.0;
    let unexposed = if is_bright { seen.bright.recip() } else { 1.0 };
    let night = seen.night.filter(|_| own.how.darkens);
    let night = night.map_or(1.0, |own| own[usize::from(part.additive)]);
    // What faces the camera keeps the size of its place, not its turn.
    let size = long(0).max(long(4)).max(long(8)).max(1e-6);
    let place = [own.matrix[12], own.matrix[13], own.matrix[14]];
    let mut tint = own.tint;
    if let Some(fade) = own.how.fade.filter(|_| part.fades) {
        let (eye, [x, y, z]) = (eye(seen.view), rdp.center);
        let away = [0, 1, 2].map(|row| {
            let at = |column: usize| own.matrix[4 * column + row];
            at(0) * x + at(1) * y + at(2) * z + at(3) - eye[row]
        });
        tint[3] *= left_at(away.iter().map(|own| own * own).sum::<f64>().sqrt(), fade);
    }
    let lamps = seen.lamps.as_ref().filter(|_| rdp.lighting && lit);
    match lamps {
        None => program.set_ints(gl, "u_lamp_count", &[0]),
        Some((share, lamps)) => {
            program.set(gl, &particle_lamps::strongest(lamps, *share, place, part.all_lamps));
        }
    }
    let matrix = Value::Matrices4(own.matrix.map(|value| value as f32).to_vec());
    program.set_one(gl, "u_model", &matrix);
    give(program, gl, "u_size", [size]);
    give(program, gl, "u_frame", [frame]);
    program.set_ints(gl, "u_count", &[rdp.frame_count as i32]);
    give(program, gl, "u_tint", tint);
    give(program, gl, "u_time", [own.seconds]);
    program.set_ints(gl, "u_lit", &[(rdp.lighting && lit).into()]);
    program.set_ints(gl, "u_occlude", &[(rdp.self_occlusion && !part.additive && lit).into()]);
    give(program, gl, "u_center", rdp.center);
    give(program, gl, "u_extents", rdp.occlusion_extents());
    program.set_ints(gl, "u_soft", &[(own.soft && seen.behind.is_some()).into()]);
    give(program, gl, "u_afar", afar(own.afar));
    give(program, gl, "u_pull", [own.how.pull]);
    give(program, gl, "u_wind", own.how.wind);
    let blown = if effect.stays { STAYS_FOR } else { f64::from(f32::MAX) };
    give(program, gl, "u_blown_for", [blown]);
    give(program, gl, "u_frame_seconds", [rdp.frame_time / 1000.0 * own.how.speed]);
    give(program, gl, "u_emissive_intensity", [own.how.glow]);
    give(program, gl, "u_unexposed", [unexposed]);
    give(program, gl, "u_night_left", [night]);
    give(program, gl, "u_grows", own.afar.map_or([0.0; 4], |own| own.grows));
}

/// What streams.vert needs of each material: the length of its pieces, tiling and boost, then the
/// part of the picture that it shows; with a flipbook the whole.
fn table(rdp: &Rdp, step: f64, part: &Part) -> Vec<f32> {
    let one = |own: &Material| {
        let long = if own.line_type == MARCHING { own.line_length * step } else { 0.0 };
        let ([left, top, wide, high], [x, y]) = (own.crop, part.texel);
        let crop = match own.movie_fps == -1.0 {
            true => [left + x, top + y, wide - 2.0 * x, high - 2.0 * y],
            false => [0.0, 0.0, 1.0, 1.0],
        };
        let [left, top, wide, high] = crop;
        [long, own.line_tiling, own.boost(), 0.0, left, top, wide, high].map(|own| own as f32)
    };
    rdp.materials.iter().take(MOST_STREAMS).flat_map(one).collect()
}

/// For the corner shader; a far distance of 0 is none at all.
fn afar(own: Option<Afar>) -> [f64; 4] {
    own.map_or([0.0; 4], |own| [own.near, own.far, own.kept, own.size])
}

fn bind(gl: &Gl, unit: u32, texture: u32) {
    gl.glActiveTexture(TEXTURE0 + unit);
    gl.glBindTexture(TEXTURE_2D, texture);
}

/// Every tick of an effect as a texture of its own.
fn ticks(gl: &Gl, rdp: &Rdp) -> Result<u32, String> {
    let mut texels = rdp.texels();
    let each = TICK_ROW / TICK_TEXELS; // ticks in a row
    let rows = texels.len().div_ceil(each).max(1);
    if rows > MOST_ROWS {
        return Err(format!("{} ticks do not fit into a texture", texels.len()));
    }
    texels.resize(rows * each, [0.0; 16]);
    let mut texture = 0;
    gl.makes_texture(&mut texture);
    bind(gl, TICKS, texture);
    gl.glTexParameteri(TEXTURE_2D, TEXTURE_MIN_FILTER, NEAREST);
    gl.glTexParameteri(TEXTURE_2D, TEXTURE_MAG_FILTER, NEAREST);
    let size = [TICK_ROW as i32, rows as i32];
    gl.takes_flat(TEXTURE_2D, 0, RGBA32F, size, (RGBA, FLOAT), &texels);
    gl.glActiveTexture(TEXTURE0);
    Ok(texture)
}

/// The numbers of the particles of a material on the card: (vertex array, buffer).
fn records(gl: &Gl, own: &[f32]) -> (u32, u32) {
    let (mut array, mut buffer) = (0, 0);
    let step = size_of::<f32>();
    gl.makes_array(&mut array);
    gl.makes_buffer(&mut buffer);
    gl.glBindVertexArray(array);
    gl.glBindBuffer(ARRAY_BUFFER, buffer);
    gl.fills_buffer(ARRAY_BUFFER, own, STATIC_DRAW);
    for (number, parts, first) in [(0, 4, 0), (1, 2, 4)] {
        gl.reads_floats(buffer, number, parts, NUMBERS * step, first * step);
        gl.glVertexAttribDivisor(number, 1); // one for each particle
    }
    gl.glBindVertexArray(0);
    (array, buffer)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_torch_stays_and_what_rises_goes() {
        let particle =
            Particle { starts: 0, life: 3, span: 3, first_tick: 0, late: 0.0, material: 0 };
        let of = |far: f64| {
            [0.0, 0.5, 1.0].map(|at| Tick {
                place: [0.0, at * far, 0.0],
                scale: [2.0; 3],
                ..Tick::default()
            })
        };
        let ticks = [of(0.1), of(5.0)].concat();
        let risen = Particle { first_tick: 3, ..particle };
        assert!(stays(&[particle], &ticks) && !stays(&[risen], &ticks));
        // One spark among ten flames does not carry them off; two do.
        assert!(stays(&[vec![particle; 9], vec![risen]].concat(), &ticks));
        assert!(!stays(&[vec![particle; 8], vec![risen; 2]].concat(), &ticks));
        assert!(!stays(&[], &ticks) && !stays(&[Particle { first_tick: 9, ..particle }], &ticks));
    }
}
