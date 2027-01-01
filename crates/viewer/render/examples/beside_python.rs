//! Lets the renderer draw into the context that a Python program has made, to compare the two
//! pictures. tests/test_rust_render.py calls it; no part of the program.
use std::ffi::{CString, c_char, c_void};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Mutex;

use anno_files::game::Game;
use anno_files::shadow_parts;
use anno_render::curves::Curves;
use anno_render::finish::Finish;
use anno_render::gl::{FRAMEBUFFER_BINDING, Gl};
use anno_render::light::{self, GameLight, Light, Model};
use anno_render::matrix::times;
use anno_render::renderer::{Frame, Renderer};
use anno_render::scene::{Alpha, Block, Caster, Corners, Kind, Material, Settings, Stream, Value};
use anno_render::split::{Own, Split};
use anno_render::sun::Shining;
use anno_render::sun_box::ShadowRules;
use anno_render::sun_parts::{Camera, Cut, Noise};
use anno_render::textures::Textures;

#[link(name = "opengl32")]
unsafe extern "system" {
    fn wglGetProcAddress(name: *const c_char) -> *const c_void;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleHandleA(name: *const c_char) -> *const c_void;
    fn GetProcAddress(module: *const c_void, name: *const c_char) -> *const c_void;
}

static ERROR: Mutex<String> = Mutex::new(String::new());

fn find(name: &str) -> *const c_void {
    let Ok(name) = CString::new(name) else { return std::ptr::null() };
    unsafe {
        // The driver says -1 to 3 for a function that it does not know.
        let there = wglGetProcAddress(name.as_ptr());
        if (-1..=3).contains(&(there as isize)) {
            GetProcAddress(GetModuleHandleA(c"opengl32".as_ptr()), name.as_ptr())
        } else {
            there
        }
    }
}

/// What Python has packed: numbers of 4 bytes, and names.
struct Told<'a>(&'a [u8]);

impl<'a> Told<'a> {
    fn bytes(&mut self, count: usize) -> Option<&'a [u8]> {
        let (own, left) = self.0.split_at_checked(count)?;
        self.0 = left;
        Some(own)
    }

    fn number(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(self.bytes(4)?.try_into().ok()?))
    }

    fn numbers<T>(&mut self, made: impl Fn([u8; 4]) -> T) -> Option<Vec<T>> {
        let count = self.number()? as usize;
        let own = self.bytes(count.checked_mul(4)?)?;
        Some(own.as_chunks::<4>().0.iter().map(|own| made(*own)).collect())
    }

    fn settings(&mut self) -> Option<Settings> {
        (0..self.number()?)
            .map(|_| {
                let length = self.number()? as usize;
                let name = String::from_utf8(self.bytes(length)?.to_vec()).ok()?;
                let (kind, parts) = (self.number()?, self.number()? as u8);
                let value = match kind {
                    0 => Value::Ints(parts, self.numbers(i32::from_le_bytes)?),
                    1 => Value::Floats(parts, self.numbers(f32::from_le_bytes)?),
                    2 => Value::Uints4(self.numbers(u32::from_le_bytes)?),
                    3 => Value::Matrices3(self.numbers(f32::from_le_bytes)?),
                    _ => Value::Matrices4(self.numbers(f32::from_le_bytes)?),
                };
                Some((name, value))
            })
            .collect()
    }

    fn material(&mut self) -> Option<Material> {
        let kind = match self.number()? {
            0 => Kind::Model,
            1 => Kind::Water,
            2 => Kind::Glass,
            _ => Kind::Decal,
        };
        let alpha = [Alpha::Opaque, Alpha::Mask, Alpha::Blend][self.number()?.min(2) as usize];
        let (has_splat, hides) = (self.number()? != 0, self.number()? != 0);
        let scroll = f64::from(f32::from_bits(self.number()?));
        let push = f32::from_bits(self.number()?);
        let limit = if alpha == Alpha::Mask { 0.4 } else { 0.0 };
        let casts = alpha != Alpha::Blend && kind == Kind::Model;
        let caster = Caster { casts, push, limit, depth_limit: 0.4, ..Caster::default() };
        let textures = self.numbers(u32::from_le_bytes)?;
        Some(Material {
            kind,
            alpha,
            scroll,
            caster,
            has_splat,
            hides_back_faces: hides,
            settings: self.settings()?,
            textures: textures.as_chunks::<2>().0.iter().map(|&[unit, own]| (unit, own)).collect(),
            ..Material::default()
        })
    }

    fn block(&mut self) -> Option<Block> {
        let (material, start, count) = (self.number()?, self.number()?, self.number()?);
        let (first, copies) = (self.number()?, self.number()?);
        let middle = self.numbers(f32::from_le_bytes)?;
        Some(Block {
            material: material as usize,
            corners: start..start.checked_add(count)?,
            copies: (copies > 0).then_some(first..first.checked_add(copies)?),
            middle: [0, 1, 2].map(|at| middle.get(at).copied().map_or(0.0, f64::from)),
        })
    }
}

/// The numbers of the test's `lights` in their order.
fn light(told: &[f32]) -> Option<Light> {
    let mut at = told.iter().copied();
    let mut one = || at.next();
    let model = one()?;
    let mut three = || Some([one()?, one()?, one()?]);
    let mut sky = [[0.0; 3]; 9];
    for color in &mut sky {
        *color = three()?;
    }
    let (sun, sun_color, shine) = (three()?, three()?, three()?);
    let (ambient, water_sun, scattered_sun) = (three()?, three()?, three()?);
    let around = [three()?, three()?, three()?];
    let ([sun_occlusion, shine_occlusion, occlusion], [exposure, brightest, white]) =
        (three()?, three()?);
    let [glow, night_glow, day] = three()?;
    let game = (model > 0.0).then_some(GameLight {
        sky_turn: None,
        bound: None,
        sky_beside: 0.0,
        night_sprites: None,
        is_day: true,
        model: if model < 2.0 { Model::Anno117 } else { Model::Anno1800 },
        shine,
        ambient,
        water_sun,
        uncapped_sun: shine, // only rocks ask for it, and none is drawn here
        scattered_sun,
        around,
        sun_occlusion,
        shine_occlusion,
        occlusion,
        exposure,
        lows: [0.1, 0.7], // as Python has them
        brightest,
        white,
        glow,
        night_glow,
    });
    let windows = [0.9, 0.3, 0.0]; // as Python has it
    Some(Light { sky, sun, sun_color, day, windows, game })
}

fn draw(told: &[u8]) -> Result<usize, String> {
    let mut told = Told(told);
    let mut read = || {
        let skinned = told.number()? != 0;
        let numbers = told.numbers(f32::from_le_bytes)?;
        let first_like = told.numbers(u32::from_le_bytes)?;
        let grounds = told.numbers(f32::from_le_bytes)?;
        let influences = told.numbers(f32::from_le_bytes)?;
        let copies = told.numbers(f32::from_le_bytes)?;
        let bones = told.numbers(f32::from_le_bytes)?;
        let blocks = (0..told.number()?).map(|_| told.block()).collect::<Option<Vec<_>>>()?;
        let materials = (0..told.number()?).map(|_| told.material()).collect::<Option<Vec<_>>>()?;
        let projection = told.numbers(f32::from_le_bytes)?;
        let view = told.numbers(f32::from_le_bytes)?;
        let light = light(&told.numbers(f32::from_le_bytes)?)?;
        let shadow = told.numbers(f32::from_le_bytes)?;
        let cut = told.numbers(f32::from_le_bytes)?;
        let finish = told.numbers(f32::from_le_bytes)?;
        let scrolled = f64::from(f32::from_bits(told.number()?));
        let numbers = (numbers, first_like, grounds, influences, copies, bones);
        Some((
            skinned,
            numbers,
            blocks,
            materials,
            projection,
            view,
            light,
            shadow,
            (cut, finish),
            scrolled,
        ))
    };
    let (
        skinned,
        numbers,
        blocks,
        materials,
        projection,
        view,
        light,
        shadow,
        (cut, finish),
        scrolled,
    ) = read().ok_or("told too little")?;
    let (numbers, first_like, grounds, influences, copies, bones) = numbers;
    let more = [
        Stream { numbers: &grounds, attributes: &[(9, 2)] },
        Stream {
            numbers: &influences,
            attributes: &[(10, 4), (11, 4), (12, 4), (13, 4), (14, 4), (15, 4)],
        },
    ];
    let more: Vec<_> = more.into_iter().filter(|stream| !stream.numbers.is_empty()).collect();
    let corners = Corners {
        skinned,
        numbers: &numbers,
        first_like: &first_like,
        more: &more,
        copies: copies.as_chunks::<4>().0,
    };
    let mut renderer = unsafe { Renderer::new(&find)? };
    renderer.model(&corners, blocks, materials)?;
    if skinned {
        renderer.pose(bones.as_chunks::<16>().0);
    }
    let matrix = |own: &[f32]| -> [f64; 16] {
        std::array::from_fn(|at| own.get(at).copied().map_or(0.0, f64::from))
    };
    let view = matrix(&view);
    let settings = light::settings(&matrix(&projection), &view, &light, !finish.is_empty());
    let frame = Frame { settings: &settings, scrolled };
    if let [scale, power, slope_power, margin, x, y, z, half, softness, samples, rows @ ..] =
        shadow.as_slice()
    {
        let far = |own: &f32| f64::from(*own);
        let rules = ShadowRules {
            bias: [far(scale), far(power)],
            slope_power: *slope_power,
            depth_margin: far(margin),
        };
        let own = Shining {
            rules: &rules,
            sun: [far(x), far(y), far(z)],
            scene: [[-far(half); 3], [far(half); 3]],
            seen: times(&matrix(&projection), &view),
            softness: *softness,
            samples: *samples as i32,
            rows: rows.as_chunks::<2>().0,
        };
        match cut_of(&cut) {
            None => renderer.cast(&own, &frame)?,
            Some((cut, size)) => {
                let camera = Camera { projection: matrix(&projection), view, size };
                if !renderer.cast_parts(&own, &cut, &camera, &frame, &mut [])? {
                    return Err("no parts for this camera".into());
                }
            }
        }
    }
    let mut finished = begin(renderer.gl(), &finish)?;
    let drawn = renderer.draw_solid(&frame)?
        + renderer.draw_blended(
            &frame,
            &view,
            |block| block.middle,
            |_gl| Settings::new(),
            None,
        )?;
    if let (Some((own, into)), [_, _, _, red, green, blue, ..]) = (&mut finished, finish.as_slice())
    {
        own.end(renderer.gl(), *into, [*red, *green, *blue], None, &light)?;
        own.forget(renderer.gl());
    }
    renderer.forget();
    Ok(drawn)
}

/// Those of the game in ANNO_GAME, which has to be the one whose light is told.
fn curves() -> Option<Curves> {
    let folder = std::env::var_os("ANNO_GAME")?;
    Curves::read(&Game::open(folder.as_ref()).ok()?).ok()
}

/// The pass that makes colours of light, if one is told, and the framebuffer that it is for.
fn begin(gl: &Gl, told: &[f32]) -> Result<Option<(Finish, u32)>, String> {
    let Some((first, rest)) = told.split_first_chunk::<9>() else { return Ok(None) };
    let [across, down, samples, _, _, _, strength, wide, high] = *first;
    let mut into = 0;
    unsafe { (gl.glGetIntegerv)(FRAMEBUFFER_BINDING, &mut into) };
    let mut own = Finish::new(gl);
    let texels = rest.iter().map(|&at| at as u8).collect();
    let noise = shadow_parts::Noise { size: [wide as i32, high as i32], texels };
    // Python knows the noise of Anno 1800 only.
    own.take_noise(gl, &noise, strength, Model::Anno1800);
    own.take_curves(gl, curves());
    own.begin(gl, [across as i32, down as i32], samples as i32)?;
    Ok(Some((own, into as u32)))
}

/// How the map of the shadow is cut, and the size of the picture.
fn cut_of(told: &[f32]) -> Option<(Cut, [i32; 2])> {
    let (sizes, rest) = told.split_first_chunk::<4>()?;
    let [across, down, wide, high] = sizes.map(|own| own as i32);
    let mut left = rest.iter().copied().map(f64::from);
    let split = numbers_of(&mut || left.next().unwrap_or(f64::NAN));
    let texels: Vec<u8> = left.map(|own| own as u8).collect();
    let noise = Noise::new([wide, high], &texels)?;
    Some((Cut { split, glide: None, noise, rise: None }, [across, down]))
}

/// Draw what *told* says; how many blocks, or -1: see `beside_python_error`.
///
/// # Safety
/// *told* has *length* bytes, and an OpenGL context is current.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn beside_python_draw(told: *const u8, length: usize) -> i64 {
    let told = unsafe { std::slice::from_raw_parts(told, length) };
    let done = catch_unwind(AssertUnwindSafe(|| draw(told)))
        .unwrap_or_else(|_| Err("an error inside".into()));
    done.map_or_else(
        |error| {
            *ERROR.lock().unwrap_or_else(|own| own.into_inner()) = error;
            -1
        },
        |drawn| drawn as i64,
    )
}

/// Make a texture of *own*: a shipped file where *across* is 0, else a picture. Its name, or 0.
///
/// # Safety
/// *own* has *length* bytes, and an OpenGL context is current.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn beside_python_texture(
    own: *const u8,
    length: usize,
    across: u32,
    down: u32,
    limit: f32,
) -> u32 {
    let own = unsafe { std::slice::from_raw_parts(own, length) };
    catch_unwind(|| {
        let gl = unsafe { Gl::load(&find) }.ok()?;
        let mut textures = Textures::new(&gl, Some(limit));
        match across {
            0 => textures.shipped(&gl, own),
            _ => textures.picture(&gl, across, down, own),
        }
    })
    .ok()
    .flatten()
    .unwrap_or(0)
}

/// Why the last draw did not work, up to *room* bytes; how many.
///
/// # Safety
/// *text* has room for them.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn beside_python_error(text: *mut u8, room: usize) -> usize {
    let error = ERROR.lock().unwrap_or_else(|own| own.into_inner());
    let count = error.len().min(room);
    unsafe { std::ptr::copy_nonoverlapping(error.as_ptr(), text, count) };
    count
}

/// How the shadow map is cut, for tests/test_rust_split.py: 81 numbers in, 57 out; the order is
/// there. 0: too few of them.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn beside_python_split(told: *const f64, out: *mut f64) -> i32 {
    let (told, out) =
        unsafe { (std::slice::from_raw_parts(told, 81), std::slice::from_raw_parts_mut(out, 57)) };
    let Some(found) = split_of(told) else { return 0 };
    if found.len() != out.len() {
        return 0;
    }
    out.copy_from_slice(&found);
    1
}

fn split_of(told: &[f64]) -> Option<Vec<f64>> {
    use anno_render::split::{Ends, Glide, PARTS};
    let mut left = told.iter().copied();
    let mut number = || left.next().unwrap_or(f64::NAN);
    let split = numbers_of(&mut number);
    let glide = Glide {
        jump: number(),
        jump_slope: number(),
        turn: number(),
        turn_range: number(),
        most: number(),
    };
    let rest = told.get(23..)?;
    let three = |at: usize| -> Option<[f64; 3]> { rest.get(at..at + 3)?.try_into().ok() };
    let sixteen = |at: usize| -> Option<[f64; 16]> { rest.get(at..at + 16)?.try_into().ok() };
    let count = split.count(rest[0], rest[1]);
    let ends = split.ends(count, rest[2], rest[3]);
    let mut gliding = Ends::new(Some(glide), split.overlap);
    gliding.next(count, split.ends(count, rest[4], rest[5]), three(6)?, three(9)?);
    let next = gliding.next(count, ends, three(12)?, three(15)?);
    let mut found = vec![count as f64, split.mixed(count) as f64];
    found.push(split.nothing_at(rest[18], rest[19]));
    found.extend(ends);
    found.extend(next);
    found.push(f64::from(u8::from(gliding.moving)));
    let mut pieces = split.pieces(count).concat();
    pieces.resize(4 * PARTS, 0.0);
    found.extend(pieces);
    let mut corners = split.corners(&sixteen(20)?, &sixteen(36)?).concat();
    corners.resize(12, 0.0);
    found.extend(corners);
    // The box of what lies between two points, if there is one, and its way into the map.
    let own = split.around(three(52)?, three(55)?);
    found.push(f64::from(u8::from(own.is_some())));
    found.extend(own.map_or([0.0; 16], |own| own.projection()));
    Some(found)
}

/// Python knows only the best level.
const WHOLE: shadow_parts::Last = shadow_parts::Last { is_whole: true, takes_all: true };

/// The rules of a game, made up by the tests: its year or 117 first.
fn numbers_of(number: &mut impl FnMut() -> f64) -> Split {
    let first = number() == 1800.0;
    let mut split = Split {
        map_size: number() as i32,
        most: number() as usize,
        step: number(),
        one: number(),
        look_range: number(),
        look_power: number(),
        half: number(),
        farthest: number(),
        overlap: number(),
        is_mixed: true, // Python knows only the best level
        unused: number(),
        nearest: number(),
        empty_depth: number(),
        plane_limit: number(),
        margin: number(),
        cells: None,
        own: Own::Anno117 { share: 0.0, start: 0.0, sky_fall: 0.0, last: WHOLE },
    };
    let [a, b, c] = [number(), number(), number()];
    split.own = if first {
        Own::Anno1800 { count: a as usize, part: b as usize, factor: c }
    } else {
        Own::Anno117 { share: a, start: b, sky_fall: c, last: WHOLE }
    };
    split
}

/// Draw what is behind a model, and nothing else, for tests/test_rust_behind.py, which has the order of the numbers.
/// 1, or -1: see `beside_python_error`.
///
/// # Safety
/// *told* has *length* numbers, and an OpenGL context is current.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn beside_python_behind(told: *const f64, length: usize) -> i64 {
    let told = unsafe { std::slice::from_raw_parts(told, length) };
    let done = catch_unwind(AssertUnwindSafe(|| behind(told)));
    match done.unwrap_or_else(|_| Err("it panicked".into())) {
        Ok(()) => 1,
        Err(error) => {
            *ERROR.lock().unwrap_or_else(|own| own.into_inner()) = error;
            -1
        }
    }
}

fn behind(told: &[f64]) -> Result<(), String> {
    use anno_render::behind::Behind;
    use anno_render::ground::{Ground, Look, plot};
    use anno_render::studio::Studio;
    use anno_render::studio_worlds::WORLDS;
    let mut left = told.iter().copied();
    let mut one = || left.next().unwrap_or(f64::NAN);
    let size = [one() as i32, one() as i32];
    let samples = one() as i32;
    let background = [one() as f32, one() as f32, one() as f32];
    let projection: [f64; 16] = std::array::from_fn(|_| one());
    let view: [f64; 16] = std::array::from_fn(|_| one());
    let world = &WORLDS[one() as usize];
    let studio = Studio {
        world,
        rotation: one(),
        strength: one(),
        opacity: one(),
        blur: one(),
        world_space: one() > 0.0,
    };
    let mut ground = Ground {
        area: Default::default(),
        cover: Default::default(),
        look: if one() > 0.0 { Look::Clear } else { Look::Quiet },
        middle: [one(), one(), one()],
        radius: one(),
        level: one(),
        marked: one() > 0.0,
        opened: one(),
        there: one(),
        width: one(),
        axes: one() > 0.0,
        plot: Vec::new(),
    };
    let outlines: Vec<Vec<[f64; 2]>> = (0..one() as usize)
        .map(|_| (0..one() as usize).map(|_| [one(), one()]).collect())
        .collect();
    ground.plot = plot(&outlines);
    let floor = ground.floor(background, &projection, &view, size);
    let gl = unsafe { Gl::load(&find)? };
    let mut into = 0;
    unsafe { (gl.glGetIntegerv)(FRAMEBUFFER_BINDING, &mut into) };
    let mut finish = Finish::new(&gl);
    let mut own = Behind::new(&gl)?;
    // The second time everything is there already, and has to give the same.
    for _ in 0..2 {
        finish.begin(&gl, size, samples)?;
        own.draw(&gl, &studio, &projection, &view, floor.as_ref())?;
        finish.end(&gl, into as u32, background, floor.as_ref(), &studio.light(&view))?;
    }
    own.forget(&gl);
    finish.forget(&gl);
    Ok(())
}

/// What a game does with its finished light, for tests/test_rust_extras.py, which has the order of the numbers.
/// *draw* fills both pictures of the bound framebuffer; *table* and *dirt* are texels and a .dds file.
///
/// # Safety
/// The pointers have the lengths beside them, and an OpenGL context is current.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn beside_python_extras(
    told: *const f64,
    length: usize,
    table: *const u8,
    table_length: usize,
    dirt: *const u8,
    dirt_length: usize,
    draw: extern "C" fn(),
) -> i64 {
    let (told, table, dirt) = unsafe {
        (
            std::slice::from_raw_parts(told, length),
            std::slice::from_raw_parts(table, table_length),
            std::slice::from_raw_parts(dirt, dirt_length),
        )
    };
    let done = catch_unwind(AssertUnwindSafe(|| extras(told, table, dirt, draw)));
    match done.unwrap_or_else(|_| Err("it panicked".into())) {
        Ok(()) => 1,
        Err(error) => {
            *ERROR.lock().unwrap_or_else(|own| own.into_inner()) = error;
            -1
        }
    }
}

fn extras(told: &[f64], table: &[u8], dirt: &[u8], draw: extern "C" fn()) -> Result<(), String> {
    use anno_files::color_table::{ColorTable, Texels};
    use anno_files::sharpen_117::Sharpen;
    use anno_files::{bloom_117, bloom_1800, eye_117};
    use anno_render::bloom::Bloom;
    use anno_render::finish::Extras;
    let mut left = told.iter().copied();
    let mut one = || left.next().unwrap_or(f64::NAN);
    let size = [one() as i32, one() as i32];
    let samples = one() as i32;
    let background = [one() as f32, one() as f32, one() as f32];
    let is_117 = one() == 117.0;
    let model = if is_117 { Model::Anno117 } else { Model::Anno1800 };
    let mut numbers = [0.0; 64];
    numbers[0] = model as i32 as f32;
    let mut light = light(&numbers).ok_or("too few numbers of a light")?;
    if let Some(own) = &mut light.game {
        (own.exposure, own.brightest, own.white) = (one() as f32, one() as f32, one() as f32);
    }
    let eye = (one() > 0.0).then(|| eye_117::Eye {
        darkest: one(),
        brightest: one(),
        skip_dark: one(),
        skip_bright: one(),
        least: one(),
        most: one(),
        speed_up: one(),
        speed_down: one(),
        goal: one(),
        // As the Python program has them typed, which this is compared with.
        bins: 64,
        weights: [0.299, 0.587, 0.114],
        pace: [0.6, 0.7],
    });
    let (table_size, white_point, weight) = (one() as usize, one(), one());
    let half = table.len() == table_size.pow(3) * 6;
    let texels =
        if half { Texels::HalfFloats(table.to_vec()) } else { Texels::Bytes(table.to_vec()) };
    let table =
        (table_size > 0).then_some(ColorTable { size: table_size, texels, white_point, weight });
    let sharpen = (one() > 0.0).then(|| Sharpen { peak: one(), white_point: one(), edge: one() });
    let row =
        |one: &mut dyn FnMut() -> f64| -> Vec<f64> { (0..one() as usize).map(|_| one()).collect() };
    let bloom = if one() == 0.0 {
        None
    } else if is_117 {
        Some(Bloom::Anno117(bloom_117::Bloom {
            threshold: one(),
            strength: one(),
            power: one(),
            radius: one(),
            weight: one(),
            dirt: one(),
            least_size: one() as i32,
            is_small: false,
            samples: row(&mut one).chunks_exact(3).map(|own| [own[0], own[1], own[2]]).collect(),
            flare: bloom_117::Flare {
                strength: one(),
                ghost_strength: one(),
                halo_strength: one(),
                dispersal: one(),
                halo_size: one(),
                distortion: one(),
                level: one() as usize,
                ghosts: one() as i32,
                blur: row(&mut one).chunks_exact(2).map(|own| [own[0], own[1]]).collect(),
            },
        }))
    } else {
        Some(Bloom::Anno1800(bloom_1800::Bloom {
            bias: one(),
            brightness: one(),
            post_blur: one(),
            limit: one(),
            steps: row(&mut one),
            weights: row(&mut one),
            // The order of default.pfx, as Python has it.
            pictures: anno_files::bloom_1800::Pictures {
                shares: vec![[0.5; 2]; 3],
                order: [[0, 1], [1, 2], [2, 1], [1, 0]],
            },
            passes: std::array::from_fn(|_| [one(), one(), one()]),
            factors: [one(), one(), one()],
        }))
    };
    let gl = unsafe { Gl::load(&find)? };
    let mut into = 0;
    unsafe { (gl.glGetIntegerv)(FRAMEBUFFER_BINDING, &mut into) };
    let mut finish = Finish::new(&gl);
    let dirt = (!dirt.is_empty()).then_some(dirt);
    let air = None;
    let (table, flare, curves) = (table.as_ref(), None, curves());
    finish.take(&gl, Some(Extras { model, curves, table, bloom, dirt, sharpen, air, flare, eye }));
    // Later everything is there already, and has to give the same; the eye then asks without waiting.
    for at in 0..4 {
        finish.begin(&gl, size, samples)?;
        draw();
        finish.look(&gl, &light, 0.1 * f64::from(at), true)?;
        finish.end(&gl, into as u32, background, None, &light)?;
    }
    finish.forget(&gl);
    Ok(())
}
