//! The one thread that draws the portraits of all editors. It owns all that
//! is heavy: the opened game, the OpenGL context on a window that is never
//! shown, and the portrait that is on show.

use std::collections::HashMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::Ordering;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use anno_portrait::assets::DEFAULT_CAMERA;
use anno_portrait::context::{Hidden, find};
use anno_portrait::{Canvas, Game, Lighting, Portrait, PortraitCam, lighting};
use windows_sys::Win32::System::Threading::{
    GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{DispatchMessageW, MSG, PM_REMOVE, PeekMessageW};

use super::hub::{Frame, HUB, Source};
use super::list;
use super::picture::{Look, over, veiled};

/// The neutral idle of a portrait; it starts again when it has ended.
const SEQUENCE: i64 = 10000;
/// From one frame to the next: 30 frames a second.
const FRAME: Duration = Duration::from_millis(33);
/// How long the thread sleeps at a time while there is nothing to draw.
const NAP: Duration = Duration::from_millis(200);
/// The shape of the picture that the game's usual camera is meant for: the
/// still pictures of the residents have 360 by 266 pixels. A `Look` says how
/// much nearer than that camera a portrait is shown.
const SHAPE: f64 = 360.0 / 266.0;
/// Where the game keeps its list of assets.
const ASSETS: &str = "data/config/export/main/asset/assets.xml";

/// What a fault that was caught has to say.
fn told(fault: &(dyn std::any::Any + Send)) -> String {
    let text = fault.downcast_ref::<String>().map(String::as_str);
    let text = text.or(fault.downcast_ref::<&str>().copied());
    format!(
        "a fault inside the drawing code: {}",
        text.unwrap_or("unknown")
    )
}

/// The whole life of the thread that was started as number `run`. No fault
/// leaves it.
pub(super) fn work(run: u64, source: &Source, before: Option<JoinHandle<()>>) {
    // A portrait that moves is never as urgent as what the user does: the
    // thread gives way to the editor and to every other program.
    // SAFETY: a thread may always set its own priority; if Windows says no,
    // the portrait is drawn at the usual one.
    unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL) };
    // One thread at a time has the game and the graphics card: two opened
    // games are twice the memory, and no graphics driver is asked for two
    // contexts at once. The thread before was told to end.
    if let Some(before) = before {
        drop(before.join());
    }
    let done = catch_unwind(AssertUnwindSafe(|| self::run(run, source)));
    let why = match done {
        Ok(Ok(())) => None,
        Ok(Err(why)) => Some(why),
        Err(fault) => Some(told(&*fault)),
    };
    // Said once and here: no editor has to be open to say it.
    if let Some(why) = &why {
        eprintln!("warning: the portraits stay still pictures: {why}");
    }
    let mut state = HUB.state();
    if state.serving == Some(run) {
        state.serving = None;
    }
    if why.is_some() {
        // Nothing can be drawn from this game any more.
        state.frame = None;
        state.broken = Some(source.clone());
    }
}

/// Whether the thread of that number is still the one to draw.
fn is_wanted(run: u64) -> bool {
    let state = HUB.state();
    !state.closing && state.serving == Some(run)
}

/// The hidden window of the OpenGL context belongs to this thread; whatever
/// Windows sends it is answered here, so that nobody waits for it.
fn answer_windows() {
    // SAFETY: the message is written by Windows before it is read, and only
    // windows of this thread get theirs here.
    unsafe {
        let mut message: MSG = std::mem::zeroed();
        while PeekMessageW(&mut message, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
            DispatchMessageW(&message);
        }
    }
}

fn run(run: u64, source: &Source) -> Result<(), String> {
    // The program may have ended, or another game been asked for, while this
    // thread waited for the one before.
    if !is_wanted(run) {
        return Ok(());
    }
    let folder = source.game.display();
    HUB.openings.fetch_add(1, Ordering::SeqCst);
    step("the thread begins");
    // The game that the whole program reads: opened once (`program/game_files.rs`).
    let game = Game::shared(&source.game)
        .map_err(|why| format!("the game in {folder} cannot be opened: {why}"))?;
    step("the game is open");
    if !is_wanted(run) {
        return Ok(());
    }
    let light = Lighting::read(&game, lighting::DEFAULT)?;
    step("its light is read");
    let hidden = Hidden::new()?;
    step("the hidden window has its context");
    // SAFETY: the context of `hidden` is current on this thread until it is
    // dropped at the end of this function, after the canvas.
    let mut canvas = unsafe { Canvas::new(&find) }?;
    canvas.lit(Some(&light));
    let camera = PortraitCam::read(&game.bytes(DEFAULT_CAMERA)?)?;
    canvas.shape = Some(SHAPE);
    step("the canvas is made");
    let done = frames(run, source, &game, &mut canvas, &camera);
    canvas.forget();
    drop(hidden);
    done
}

/// The model file of every portrait of the game, by its GUID. The unpacked
/// `assets.xml` of the program is read if it has the portraits: one file on
/// the disk, of which only a piece at a time is in memory. Else the game's
/// own, out of its archives, which give a file only as a whole.
fn models(source: &Source, game: &Game) -> Result<HashMap<i64, String>, String> {
    let unpacked = source.assets.as_ref();
    let unpacked = unpacked.and_then(|file| std::fs::File::open(file).ok());
    let unpacked = unpacked.and_then(|file| list::models(file, list::PIECE).ok());
    if let Some(all) = unpacked.filter(|all| !all.is_empty()) {
        return Ok(all);
    }
    let whole = game.bytes(ASSETS)?;
    list::models(&whole[..], list::PIECE).map_err(|why| format!("the list of assets: {why}"))
}

/// The portrait of that GUID, read from the game and put on the card.
fn taken(
    guid: u32,
    files: &HashMap<i64, String>,
    game: &Game,
    canvas: &mut Canvas,
) -> Result<Portrait, String> {
    let file = files.get(&i64::from(guid));
    let file = file.ok_or(format!("the game has no portrait {guid}"))?;
    step("the portraits are listed");
    let mut portrait = Portrait::load(game, file)?;
    step("a portrait is read");
    canvas.take(&portrait)?;
    step("it is on the card");
    // The card has the meshes and the textures now. From here on only the
    // bones are asked for, and the files would lie in memory for nothing.
    portrait.pictures = HashMap::new();
    (portrait.numbers, portrait.more) = (Vec::new(), Vec::new());
    portrait.first_like = Vec::new();
    step("its files are let go");
    Ok(portrait)
}

/// The game's camera, moved up so far that a portrait with those `bounds`
/// stands lower in the picture by `look.lower` of the picture's height.
fn lowered(usual: &PortraitCam, look: &Look, bounds: &[[f64; 3]; 2]) -> PortraitCam {
    let dot = |one: [f64; 3], other: [f64; 3]| -> f64 {
        (0..3).map(|axis| one[axis] * other[axis]).sum()
    };
    // The portrait stands in the viewer's space, which is the game's with x
    // the other way round; the camera is in the game's.
    let middle = [0, 1, 2].map(|axis| (bounds[0][axis] + bounds[1][axis]) / 2.0);
    let away = [-middle[0], middle[1], middle[2]];
    let away: [f64; 3] = std::array::from_fn(|axis| away[axis] - usual.from[axis]);
    // How far away the portrait is, along the camera's look.
    let far = dot(away, usual.direction);
    // What is up in the picture: the camera's `up` without what of it lies
    // along its look.
    let along = dot(usual.up, usual.direction);
    let up: [f64; 3] = std::array::from_fn(|axis| usual.up[axis] - along * usual.direction[axis]);
    let length = dot(up, up).sqrt();
    // The height of what the picture shows where the portrait stands.
    let height = 2.0 * far * (0.5 * usual.fov).tan() / SHAPE / look.zoom;
    let by = look.lower * height / length;
    if look.lower == 0.0 || !by.is_finite() || far <= 0.0 {
        return *usual;
    }
    let mut moved = *usual;
    for axis in 0..3 {
        moved.from[axis] += by * up[axis];
        moved.at[axis] += by * up[axis];
    }
    moved
}

/// The time that a portrait has played. It stands still while nobody looks,
/// so that the portrait goes on where it was and does not jump.
#[derive(Default)]
struct Played {
    so_far: Duration,
    /// Since when it runs; None: it stands still.
    since: Option<Instant>,
}

impl Played {
    fn stop(&mut self) {
        let since = self.since.take();
        self.so_far += since.map_or(Duration::ZERO, |since| since.elapsed());
    }

    /// The seconds so far; from now on it runs.
    fn seconds(&mut self) -> f64 {
        self.stop();
        self.since = Some(Instant::now());
        self.so_far.as_secs_f64()
    }
}

/// Tells the test that prints it how the thread starts: it has done that
/// step now, and this is what the program has in memory.
#[cfg(test)]
fn step(done: &'static str) {
    let memory = super::measure::memory_megabytes().0;
    let steps = super::hub::STEPS.lock();
    let mut steps = steps.unwrap_or_else(std::sync::PoisonError::into_inner);
    steps.push((done, Instant::now(), memory));
}

#[cfg(not(test))]
fn step(_: &'static str) {}

/// Tells the test that measures it where the time of a frame goes: how long
/// each part of it lasts, and how long the thread runs for it.
#[cfg(test)]
struct Lap {
    at: Instant,
    cycles: u64,
}

#[cfg(test)]
impl Lap {
    fn begin() -> Self {
        use super::measure::{this_thread, thread_cycles};
        Self {
            at: Instant::now(),
            cycles: thread_cycles(this_thread()),
        }
    }

    /// That part of the frame went from the part before until now.
    fn spent(&mut self, part: usize) {
        let now = Self::begin();
        let lasted = now.at.duration_since(self.at).as_nanos() as u64;
        super::hub::SPENT[part].fetch_add(lasted, Ordering::Relaxed);
        super::hub::WORKED[part].fetch_add(now.cycles - self.cycles, Ordering::Relaxed);
        *self = now;
    }
}

/// The program itself measures nothing.
#[cfg(not(test))]
struct Lap;

#[cfg(not(test))]
impl Lap {
    fn begin() -> Self {
        Self
    }

    fn spent(&mut self, _: usize) {}
}

/// Draw what is wanted until the thread is to end: the program ends, another
/// thread has taken over, or nothing was there to draw for too long. An
/// error here is one after which nothing can be drawn any more.
fn frames(
    run: u64,
    source: &Source,
    game: &Game,
    canvas: &mut Canvas,
    camera: &PortraitCam,
) -> Result<(), String> {
    let mut files: Option<Result<HashMap<i64, String>, String>> = None;
    // The portrait on the card, by its GUID, and how long it has played. It
    // stays there while nothing is wanted: the next editor often shows the
    // same residents.
    let mut shown: Option<(u32, Portrait, Played)> = None;
    // The wish that could not be met.
    let mut refused = None;
    // When the next frame is due. Windows wakes a sleeper only every 15.6
    // ms, so each frame is timed from when the one before was due, not
    // from when it was drawn: late frames are made up for.
    let mut due = Instant::now();
    // The wish that the frame on the card was begun for.
    let mut begun = None;
    // When something was there to draw the last time.
    let mut needed = Instant::now();
    loop {
        answer_windows();
        let wanted = {
            let mut state = HUB.state();
            if state.closing || state.serving != Some(run) {
                return Ok(());
            }
            // A frame that was not fetched says that nobody looks either: a
            // dialog is open, or the editor is busy.
            let looked_at = state.watched && state.frame.is_none();
            let wanted = state.wanted.clone();
            let wanted = wanted.filter(|own| looked_at && refused != Some(own.number));
            let Some(wanted) = wanted else {
                let left = state.idle.saturating_sub(needed.elapsed());
                if left.is_zero() {
                    // From here on the next look at a picture starts a new thread.
                    state.serving = None;
                    return Ok(());
                }
                if let Some((_, _, played)) = shown.as_mut() {
                    played.stop();
                }
                drop(HUB.wake.wait_timeout(state, left.min(NAP)));
                continue;
            };
            // The next frame of the same wish has its time; a new wish is
            // begun at once.
            let left = due.saturating_duration_since(Instant::now());
            if begun == Some(wanted.number) && !left.is_zero() {
                drop(HUB.wake.wait_timeout(state, left));
                continue;
            }
            wanted
        };
        needed = Instant::now();
        if shown.as_ref().is_none_or(|own| own.0 != wanted.portrait) {
            // The one before goes first: two of them are twice the memory.
            shown = None;
            let read = catch_unwind(AssertUnwindSafe(|| {
                let files = files.get_or_insert_with(|| models(source, game)).as_ref();
                taken(wanted.portrait, files.map_err(Clone::clone)?, game, canvas)
            }));
            match read.unwrap_or_else(|fault| Err(told(&*fault))) {
                Ok(portrait) => shown = Some((wanted.portrait, portrait, Played::default())),
                Err(why) => {
                    refused = Some(wanted.number);
                    eprintln!("warning: the portrait stays a still picture: {why}");
                    let mut state = HUB.state();
                    if state.source.as_ref() == Some(source) {
                        // No editor asks for it a second time.
                        state.bad.push(wanted.portrait);
                    }
                    if state.number == wanted.number {
                        state.failed = Some(wanted.number);
                    }
                    continue;
                }
            }
        }
        let Some((_, portrait, played)) = shown.as_mut() else {
            continue;
        };
        let mut lap = Lap::begin();
        // The frame that the card was told to draw the last time round is
        // fetched now, when it has long finished it: waiting for the card
        // is what would cost the processor's time.
        let fetched = canvas
            .finish_cut_out()
            .filter(|_| begun == Some(wanted.number));
        lap.spent(0);
        let bones = portrait.bones(SEQUENCE, played.seconds());
        lap.spent(1);
        // Each wish has its own look at the portrait.
        let look = &*wanted.look;
        canvas.zoom = look.zoom;
        canvas.camera = Some(lowered(camera, look, &portrait.bounds));
        canvas.start_cut_out(&bones, [wanted.size.0, wanted.size.1])?;
        lap.spent(2);
        begun = Some(wanted.number);
        let fetched = fetched.filter(|pixels| pixels.len() == look.backdrop.len());
        let pixels = fetched.map(|mut pixels| {
            over(&mut pixels, &look.backdrop);
            if look.veil.len() == pixels.len() {
                veiled(&mut pixels, &look.veil);
            }
            pixels
        });
        lap.spent(3);
        #[cfg(test)]
        super::hub::SPENT[4].fetch_add(1, Ordering::Relaxed);
        let now = Instant::now();
        due = (due + FRAME).max(now);
        if let Some(pixels) = pixels {
            let mut state = HUB.state();
            if state.number == wanted.number {
                let number = wanted.number;
                state.frame = Some(Frame { number, pixels });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A camera two units before the portrait, which looks along -z with y
    /// up; its angle shows 2 units from left to right there.
    fn camera() -> PortraitCam {
        PortraitCam {
            fov: 2.0 * 0.5_f64.atan(),
            from: [0.5, 1.0, 2.0],
            at: [0.5, 1.0, 0.0],
            up: [0.0, 1.0, 0.0],
            direction: [0.0, 0.0, -1.0],
        }
    }

    fn look(zoom: f64, lower: f64) -> Look {
        Look {
            backdrop: Vec::new(),
            veil: Vec::new(),
            zoom,
            lower,
        }
    }

    #[test]
    fn a_portrait_is_moved_down_by_moving_the_camera_up() {
        // The viewer has x the other way round: the portrait is at x 0.5.
        let bounds = [[-1.0, 0.0, -0.5], [0.0, 2.0, 0.5]];
        assert_eq!(lowered(&camera(), &look(1.3, 0.0), &bounds), camera());
        // The picture of 360 by 266 shows 2 units across there, and so
        // 2 * 266 / 360 from top to bottom; a tenth of that.
        let moved = lowered(&camera(), &look(1.0, 0.1), &bounds);
        let by = 0.1 * 2.0 * 266.0 / 360.0;
        assert!((moved.from[1] - (1.0 + by)).abs() < 1e-9, "{moved:?}");
        assert!((moved.at[1] - (1.0 + by)).abs() < 1e-9);
        assert_eq!((moved.from[0], moved.from[2]), (0.5, 2.0));
        assert_eq!((moved.at[0], moved.at[2]), (0.5, 0.0));
        assert_eq!((moved.fov, moved.up), (camera().fov, camera().up));
        // Twice as near, the picture shows half of it.
        let nearer = lowered(&camera(), &look(2.0, 0.1), &bounds);
        assert!((nearer.from[1] - (1.0 + by / 2.0)).abs() < 1e-9);
        // A portrait behind the camera is left where it is.
        let behind = [[-1.0, 0.0, 4.0], [0.0, 2.0, 5.0]];
        assert_eq!(lowered(&camera(), &look(1.0, 0.1), &behind), camera());
    }
}
