//! A program on the graphics card, and what its settings are set to.
use std::cell::Cell;
use std::collections::HashMap;
use std::ffi::{CString, c_char};
use std::panic::Location;
use std::time::{Duration, Instant};

use crate::gl::*;
use crate::scene::{Settings, Value};
use crate::usual;

/// What a thread gave the driver of its time to build programs: to begin them, and to wait until they are done.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Spent {
    pub time: Duration,
    /// How many were begun.
    pub programs: u32,
}

thread_local! {
    static SLOWEST: Cell<Option<(Duration, Where)>> = const { Cell::new(None) };
    static SPENT: Cell<Spent> = const { Cell::new(Spent { time: Duration::ZERO, programs: 0 }) };
}

/// The place in our sources that asked for a program.
pub type Where = &'static Location<'static>;

/// The one program that took this thread longest since the last call, to begin it or to wait for it, and who wanted it.
pub fn slowest() -> Option<(Duration, Where)> {
    SLOWEST.take()
}

/// All that this thread has spent so far.
pub fn spent() -> Spent {
    SPENT.get()
}

/// Do that, and count its time.
fn counted<T>(programs: u32, by: Where, does: impl FnOnce() -> T) -> T {
    let since = Instant::now();
    let done = does();
    let own = SPENT.get();
    let took = since.elapsed();
    if SLOWEST.get().is_none_or(|(longest, _)| took > longest) {
        SLOWEST.set(Some((took, by)));
    }
    let time = own.time + took;
    SPENT.set(Spent { time, programs: own.programs + programs });
    done
}

const LONGEST_NAME: usize = 256;
const LONGEST_TOLD: usize = 8192;

pub struct Program {
    pub id: u32,
    /// Which of `settings` has that name.
    numbers: HashMap<String, usize>,
    settings: Vec<Setting>,
    /// Where the settings of the materials of a model are in `settings`, and which model that is.
    known: (u64, Vec<(usize, usize)>),
    /// What `TELLS_UNSET` says of it.
    title: String,
}

struct Setting {
    place: i32,
    /// What the card has already.
    given: Option<Value>,
}

impl Setting {
    fn set(&mut self, gl: &Gl, value: &Value) {
        if self.given.as_ref() != Some(value) {
            send(gl, self.place, value);
            self.given = Some(value.clone());
        }
    }
}

/// A program that the driver builds; nobody has asked yet how it came out, which would wait.
pub struct Begun {
    id: u32,
    shaders: Vec<u32>,
    title: String,
    by: Where,
}

/// For finding faults: where that is set, each program tells what it needs and nobody ever told it, so it stayed 0.
const TELLS_UNSET: &str = "ANNO_TELLS_UNSET";

/// What the last of those texts is: how long, how it begins, and what it defines.
fn title(texts: &[(u32, &str)]) -> String {
    let Some((_, text)) = texts.last().filter(|_| std::env::var_os(TELLS_UNSET).is_some()) else {
        return String::new();
    };
    let first = text.lines().find(|own| own.starts_with("//")).unwrap_or("");
    let defines = text.lines().filter_map(|own| own.strip_prefix("#define "));
    let defines: Vec<_> = defines.map(|own| own.chars().take(24).collect::<String>()).collect();
    format!("{} lines, {first:.70}, defines {}", text.lines().count(), defines.join(" / "))
}

impl Begun {
    #[track_caller]
    pub fn new(gl: &Gl, vertex: &str, fragment: &str) -> Self {
        Self::of(gl, &[(VERTEX_SHADER, vertex), (FRAGMENT_SHADER, fragment)])
    }

    /// Of any kinds of shaders, each with its text.
    #[track_caller]
    pub fn of(gl: &Gl, texts: &[(u32, &str)]) -> Self {
        let by = Location::caller();
        counted(1, by, || Self::begins(gl, texts, by))
    }

    fn begins(gl: &Gl, texts: &[(u32, &str)], by: Where) -> Self {
        let id = gl.glCreateProgram();
        let one = |&(kind, text): &(u32, &str)| {
            let shader = gl.glCreateShader(kind);
            let (texts, length) = (text.as_ptr().cast::<c_char>(), text.len() as i32);
            // SAFETY: the context is current on this thread (`Gl::load`); one text and its
            // length, which the driver copies.
            unsafe { (gl.glShaderSource)(shader, 1, &texts, &length) };
            gl.glCompileShader(shader);
            gl.glAttachShader(id, shader);
            crate::pause::gives();
            shader
        };
        let shaders = texts.iter().map(one).collect();
        gl.glLinkProgram(id);
        crate::pause::gives();
        Self { id, shaders, title: title(texts), by }
    }

    pub fn forget(self, gl: &Gl) {
        self.shaders.iter().for_each(|&own| gl.glDeleteShader(own));
        gl.glDeleteProgram(self.id);
    }

    /// Whether the driver is through with it; it is not waited for.
    pub fn is_built(&self, gl: &Gl) -> bool {
        let mut is_built = 1;
        // SAFETY: the context is current on this thread (`Gl::load`); the driver writes one number.
        unsafe { (gl.glGetProgramiv)(self.id, COMPLETION_STATUS, &mut is_built) };
        is_built != 0
    }

    /// Wait until it is built. The program is in use afterwards.
    pub fn done(self, gl: &Gl) -> Result<Program, String> {
        counted(0, self.by, || self.waits(gl))
    }

    /// It pauses (`crate::pause`) also when it is built: what draws a picture must never be asked to stop here.
    fn waits(self, gl: &Gl) -> Result<Program, String> {
        let id = self.id;
        crate::pause::gives();
        crate::pause::until(|| self.is_built(gl));
        let of = |own| {
            // SAFETY: as below, about a shader.
            unsafe { told(own, COMPILE_STATUS, gl.glGetShaderiv, gl.glGetShaderInfoLog) }
        };
        // SAFETY: these two functions tell about a program, on a context that is current
        // (`Gl::load`).
        let linked = || unsafe { told(id, LINK_STATUS, gl.glGetProgramiv, gl.glGetProgramInfoLog) };
        let mut all = self.shaders.iter();
        if let Err(why) = all.try_for_each(|&own| of(own)).and_then(|()| linked()) {
            self.forget(gl);
            return Err(why);
        }
        // They stay as long as the program has them.
        self.shaders.iter().for_each(|&own| gl.glDeleteShader(own));
        let (names, settings): (Vec<_>, Vec<_>) = places(gl, id)
            .into_iter()
            .map(|(name, place)| (name, Setting { place, given: None }))
            .unzip();
        let numbers = names.into_iter().enumerate().map(|(at, name)| (name, at)).collect();
        let title = self.title;
        let mut own = Program { id, numbers, settings, known: (0, Vec::new()), title };
        gl.glUseProgram(id);
        crate::lamps::attach(gl, id);
        for (name, value) in usual::all() {
            own.set_one(gl, name, &value);
        }
        Ok(own)
    }
}

impl Program {
    /// It is in use afterwards.
    #[track_caller]
    pub fn new(gl: &Gl, vertex: &str, fragment: &str) -> Result<Self, String> {
        Begun::new(gl, vertex, fragment).done(gl)
    }

    /// Set what is not set so already, in the program that is in use. One that it does not have
    /// is left out: the versions of a shader share their settings.
    pub fn set(&mut self, gl: &Gl, settings: &Settings) {
        for (name, value) in settings {
            self.set_one(gl, name, value);
        }
    }

    pub fn set_one(&mut self, gl: &Gl, name: &str, value: &Value) {
        if let Some(&at) = self.numbers.get(name) {
            self.settings[at].set(gl, value);
        }
    }

    /// As `set_one`, for what is set hundreds of times in a picture: nothing is made for it.
    pub fn set_floats(&mut self, gl: &Gl, name: &str, parts: u8, own: &[f32]) {
        let Some(&at) = self.numbers.get(name) else { return };
        let setting = &mut self.settings[at];
        match &mut setting.given {
            Some(Value::Floats(same, given)) if *same == parts && given.len() == own.len() => {
                if given == own {
                    return;
                }
                given.copy_from_slice(own);
            }
            given => *given = Some(Value::Floats(parts, own.to_vec())),
        }
        setting.given.iter().for_each(|value| send(gl, setting.place, value));
    }

    /// The same for whole numbers.
    pub fn set_ints(&mut self, gl: &Gl, name: &str, own: &[i32]) {
        let Some(&at) = self.numbers.get(name) else { return };
        let setting = &mut self.settings[at];
        match &mut setting.given {
            Some(Value::Ints(1, given)) if given.len() == own.len() => {
                if given == own {
                    return;
                }
                given.copy_from_slice(own);
            }
            given => *given = Some(Value::Ints(1, own.to_vec())),
        }
        setting.given.iter().for_each(|value| send(gl, setting.place, value));
    }

    /// The same for a material of the *model* with that number, not 0. All of its materials have
    /// the same settings in the same order (`usual::complete`), so each name is looked up once.
    pub fn set_material(&mut self, gl: &Gl, settings: &Settings, model: u64) {
        if self.known.0 != model {
            let own = settings.iter().enumerate();
            let found = own.filter_map(|(at, own)| Some((at, *self.numbers.get(&own.0)?)));
            self.known = (model, found.collect());
        }
        for &(from, into) in &self.known.1 {
            self.settings[into].set(gl, &settings[from].1);
        }
    }
}

/// `TELLS_UNSET`. Programs that got nothing at all beside `usual` were not used.
impl Drop for Program {
    fn drop(&mut self) {
        if self.title.is_empty() {
            return;
        }
        let of = |own: bool| {
            let all =
                self.numbers.iter().filter(|(_, at)| self.settings[**at].given.is_some() == own);
            let mut names: Vec<&str> = all.map(|(name, _)| name.as_str()).collect();
            names.sort_unstable();
            names
        };
        let usual: Vec<_> = usual::all().collect();
        let (set, unset) = (of(true), of(false));
        if set.iter().any(|own| usual.iter().all(|(name, _)| name != own)) && !unset.is_empty() {
            println!("PROGRAM {} ({})", self.id, self.title);
            println!("NEVER SET in program {}: {}", self.id, unset.join(" "));
            println!("SET in program {}: {}", self.id, set.join(" "));
        }
    }
}

/// Where each setting of a program is, by its name.
fn places(gl: &Gl, program: u32) -> HashMap<String, i32> {
    let (mut found, mut count) = (HashMap::new(), 0);
    // SAFETY: the context is current on this thread (`Gl::load`); the driver writes one number.
    unsafe { (gl.glGetProgramiv)(program, ACTIVE_UNIFORMS, &mut count) };
    for number in 0..count.max(0) as u32 {
        let (mut length, mut size, mut kind) = (0, 0, 0);
        let mut text = [0_u8; LONGEST_NAME];
        // SAFETY: the context is current on this thread (`Gl::load`); the driver writes at most
        // LONGEST_NAME bytes, for which there is room, and one number each into the others.
        unsafe {
            (gl.glGetActiveUniform)(
                program,
                number,
                LONGEST_NAME as i32,
                &mut length,
                &mut size,
                &mut kind,
                text.as_mut_ptr().cast(),
            );
        }
        let name = String::from_utf8_lossy(&text[..length.max(0) as usize]);
        // A list is told by its first element.
        let name = name.strip_suffix("[0]").unwrap_or(&name).to_owned();
        let Ok(asked) = CString::new(name.as_str()) else { continue };
        // SAFETY: the context is current on this thread (`Gl::load`); the name is a text of C that
        // ends with 0.
        let place = unsafe { (gl.glGetUniformLocation)(program, asked.as_ptr()) };
        if place >= 0 {
            found.insert(name, place); // the others are in a block
        }
    }
    found
}

fn send(gl: &Gl, place: i32, value: &Value) {
    let each = |length: usize, parts: usize| (length / parts) as i32;
    // SAFETY: the context is current on this thread (`Gl::load`); the driver reads *count* times so many
    // numbers as the function has in its name, and `each` counts how many of those the list has.
    unsafe {
        match value {
            Value::Ints(parts, own) => {
                let count = each(own.len(), usize::from(*parts));
                match parts {
                    1 => (gl.glUniform1iv)(place, count, own.as_ptr()),
                    2 => (gl.glUniform2iv)(place, count, own.as_ptr()),
                    3 => (gl.glUniform3iv)(place, count, own.as_ptr()),
                    _ => unreachable!("no shader of the scene has {parts} together"),
                }
            }
            Value::Floats(parts, own) => {
                let count = each(own.len(), usize::from(*parts));
                match parts {
                    1 => (gl.glUniform1fv)(place, count, own.as_ptr()),
                    2 => (gl.glUniform2fv)(place, count, own.as_ptr()),
                    3 => (gl.glUniform3fv)(place, count, own.as_ptr()),
                    4 => (gl.glUniform4fv)(place, count, own.as_ptr()),
                    _ => unreachable!("no shader of the scene has {parts} together"),
                }
            }
            Value::Uints4(own) => (gl.glUniform4uiv)(place, each(own.len(), 4), own.as_ptr()),
            Value::Matrices3(own) => {
                (gl.glUniformMatrix3fv)(place, each(own.len(), 9), 0, own.as_ptr());
            }
            Value::Matrices4(own) => {
                (gl.glUniformMatrix4fv)(place, each(own.len(), 16), 0, own.as_ptr());
            }
        }
    }
}

type Asks = unsafe extern "system" fn(u32, u32, *mut i32);
type Tells = unsafe extern "system" fn(u32, i32, *mut i32, *mut c_char);

/// What the driver says about a shader or a program that did not work.
///
/// # Safety
/// The two are the functions of a context that is current, for a shader or for a program.
unsafe fn told(own: u32, what: u32, asks: Asks, tells: Tells) -> Result<(), String> {
    let (mut good, mut length, mut text) = (0, 0, vec![0_u8; LONGEST_TOLD]);
    // SAFETY: the caller holds what is asked for above; the text has room for LONGEST_TOLD bytes, and
    // each of the others for the one number that is written.
    unsafe {
        asks(own, what, &mut good);
        if good != 0 {
            return Ok(());
        }
        tells(own, LONGEST_TOLD as i32, &mut length, text.as_mut_ptr().cast());
    }
    text.truncate(length.max(0) as usize);
    Err(format!("a shader does not work: {}", String::from_utf8_lossy(&text)))
}
