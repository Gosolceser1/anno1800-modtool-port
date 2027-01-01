//! The one thread that draws the portraits of all editors. It owns all that
//! is heavy: the opened game, the OpenGL context on a window that is never
//! shown, and the portrait that is on show.

use std::collections::HashMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::Ordering;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use anno_portrait::assets::{DEFAULT_CAMERA, portraits};
use anno_portrait::context::{Hidden, find};
use anno_portrait::{Canvas, Game, Lighting, Portrait, PortraitCam, lighting};
use windows_sys::Win32::UI::WindowsAndMessaging::{DispatchMessageW, MSG, PM_REMOVE, PeekMessageW};

use super::hub::{Frame, HUB, Source};
use super::picture::over;

/// The neutral idle of a portrait; it starts again when it has ended.
const SEQUENCE: i64 = 10000;
/// From one frame to the next: 30 frames a second.
const FRAME: Duration = Duration::from_millis(33);
/// How long the thread sleeps at a time while there is nothing to draw.
const NAP: Duration = Duration::from_millis(200);
/// The framing of the still pictures of 2022: the game's usual camera for a
/// picture of 360 by 266, 1.3 times nearer, the top edge kept.
const ZOOM: f64 = 1.3;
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
    let game = Game::open(&source.game)
        .map_err(|why| format!("the game in {folder} cannot be opened: {why}"))?;
    if !is_wanted(run) {
        return Ok(());
    }
    let light = Lighting::read(&game, lighting::DEFAULT)?;
    let hidden = Hidden::new()?;
    // SAFETY: the context of `hidden` is current on this thread until it is
    // dropped at the end of this function, after the canvas.
    let mut canvas = unsafe { Canvas::new(&find) }?;
    canvas.lit(Some(&light));
    canvas.camera = Some(PortraitCam::read(&game.bytes(DEFAULT_CAMERA)?)?);
    (canvas.zoom, canvas.shape) = (ZOOM, Some(SHAPE));
    let done = frames(run, source, &game, &mut canvas);
    canvas.forget();
    drop(hidden);
    done
}

/// The model file of every portrait of the game, by its GUID. The unpacked
/// `assets.xml` of the program is read if it has the portraits (one file on
/// the disk); else the game's own, out of its archives.
fn models(source: &Source, game: &Game) -> Result<HashMap<i64, String>, String> {
    let listed = |text: &[u8]| -> HashMap<i64, String> {
        let (all, _) = portraits(&String::from_utf8_lossy(text));
        all.into_iter().map(|own| (own.guid, own.cfg)).collect()
    };
    let unpacked = source.assets.as_ref();
    let unpacked = unpacked.and_then(|file| std::fs::read(file).ok());
    match unpacked
        .map(|text| listed(&text))
        .filter(|all| !all.is_empty())
    {
        Some(all) => Ok(all),
        None => Ok(listed(&game.bytes(ASSETS)?)),
    }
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

/// Draw what is wanted until the thread is to end: the program ends, another
/// thread has taken over, or nothing was there to draw for too long. An
/// error here is one after which nothing can be drawn any more.
fn frames(run: u64, source: &Source, game: &Game, canvas: &mut Canvas) -> Result<(), String> {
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
                let files = files.map_err(Clone::clone)?;
                let guid = wanted.portrait;
                let file = files.get(&i64::from(guid));
                let file = file.ok_or(format!("the game has no portrait {guid}"))?;
                let portrait = Portrait::load(game, file)?;
                canvas.take(&portrait)?;
                Ok(portrait)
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
        // The frame that the card was told to draw the last time round is
        // fetched now, when it has long finished it: waiting for the card
        // is what would cost the processor's time.
        let fetched = canvas
            .finish_cut_out()
            .filter(|_| begun == Some(wanted.number));
        let bones = portrait.bones(SEQUENCE, played.seconds());
        canvas.start_cut_out(&bones, [wanted.size.0, wanted.size.1])?;
        begun = Some(wanted.number);
        let fetched = fetched.filter(|pixels| pixels.len() == wanted.backdrop.len());
        let pixels = fetched.map(|mut pixels| {
            over(&mut pixels, &wanted.backdrop);
            pixels
        });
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
