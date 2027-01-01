//! The picture of a kind of residents, alive: the game's own portrait of them,
//! drawn again and again by one thread of its own and shown in place of the
//! still picture.
//!
//! The editor shows the still picture first and keeps it whenever this cannot
//! work: no game folder, a graphics card that is too old, a portrait that
//! cannot be read, any fault while drawing. Then one line goes to the log and
//! nothing else happens.
//!
//! The thread owns all that is heavy: the opened game, the OpenGL context on a
//! window that is never shown, and the one portrait that is on show. The editor
//! tells it what to show and looks for a finished frame each time its loop
//! comes round; a frame that was not fetched is replaced by the next one.
#![cfg_attr(not(feature = "live-portraits"), allow(dead_code))]

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use image::RgbaImage;
use windows_sys::Win32::UI::WindowsAndMessaging::IsIconic;

use crate::program::resources::Resources;
use crate::ui::native::NativeForm;

/// `MODTOOL_LIVE_PORTRAITS=0` keeps the still pictures.
pub const SWITCH_ENV: &str = "MODTOOL_LIVE_PORTRAITS";
/// The game folder to draw from, for a run that has none of its own (tests).
pub const GAME_ENV: &str = "MODTOOL_LIVE_PORTRAITS_GAME";
/// Threads that are drawing portraits now.
static WORKERS: AtomicUsize = AtomicUsize::new(0);

/// Set while the program ends: every thread gives back what it has.
static CLOSING: AtomicBool = AtomicBool::new(false);

/// How long the program waits at its end for a thread that is still giving
/// back the game and the graphics card.
const LAST_WAIT: Duration = Duration::from_secs(3);

/// Kept by the program as long as it runs. When it is dropped, the threads
/// that draw portraits are told to end and are waited for, so that none of
/// them is cut off in the middle of the graphics driver.
pub struct EndOnExit;

impl Drop for EndOnExit {
    fn drop(&mut self) {
        CLOSING.store(true, Ordering::SeqCst);
        let begins = Instant::now();
        while WORKERS.load(Ordering::SeqCst) > 0 && begins.elapsed() < LAST_WAIT {
            std::thread::sleep(Duration::from_millis(5));
        }
        CLOSING.store(false, Ordering::SeqCst);
    }
}

impl Shared {
    /// Whether the thread is to end: its editor has closed, or the program.
    fn is_over(state: &State) -> bool {
        state.quit || CLOSING.load(Ordering::SeqCst)
    }
}

/// What the editor wants to see.
#[derive(Clone)]
struct Wanted {
    /// Which wish this is; frames carry the number of theirs.
    number: u64,
    /// The GUID of the game's Portrait asset.
    portrait: u32,
    size: (u32, u32),
    /// What is behind the portrait: red, green, blue, alpha of every pixel.
    backdrop: Arc<Vec<u8>>,
}

struct Frame {
    number: u64,
    pixels: Vec<u8>,
}

#[derive(Default)]
struct State {
    wanted: Option<Wanted>,
    /// Counts the wishes, also the wish to show nothing.
    number: u64,
    /// The newest frame that was not fetched yet.
    frame: Option<Frame>,
    /// Why a wish could not be met; without a number: why nothing can be drawn
    /// any more.
    failed: Option<(Option<u64>, String)>,
    quit: bool,
}

#[derive(Default)]
struct Shared {
    state: Mutex<State>,
    wake: Condvar,
    /// Whether anybody can see the picture now.
    watched: AtomicBool,
    /// Whether the thread has ended.
    over: AtomicBool,
}

impl Shared {
    /// A thread that broke down while it held the lock left nothing half done.
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Where the thread gets the game from.
#[derive(Clone)]
struct Source {
    game: PathBuf,
    /// The unpacked `assets.xml`, if the program has one.
    assets: Option<PathBuf>,
}

/// What is on show.
struct Showing {
    var: String,
    portrait: u32,
    size: (u32, u32),
    number: u64,
    /// The still picture, for the day the portrait cannot be drawn.
    fallback: &'static str,
    /// Whether a frame of it has reached the control.
    arrived: bool,
}

/// The live portrait of one editor.
#[derive(Default)]
pub(crate) struct LivePortrait {
    /// Whether it was looked up if portraits can be drawn at all.
    decided: bool,
    source: Option<Source>,
    shared: Option<Arc<Shared>>,
    thread: Option<JoinHandle<()>>,
    showing: Option<Showing>,
    /// The portraits that could not be drawn; they are not asked for again.
    refused: Vec<u32>,
    /// Frames put on the control, and the time that took.
    pub(crate) frames: u64,
    pub(crate) spent: Duration,
}

/// Whether the user, or who started the program, wants the portraits alive:
/// the setting `animation` of `AssetEditor.ini`, and not `MODTOOL_LIVE_PORTRAITS=0`.
fn switched_on(resources: &Resources) -> bool {
    if switched_off(std::env::var(SWITCH_ENV).ok().as_deref()) {
        return false;
    }
    let home = crate::program::paths::home(resources);
    modtool_features::settings::Settings::load(&home).is_ok_and(|load| load.settings.animation)
}

/// What `MODTOOL_LIVE_PORTRAITS` says: only "0" keeps the still pictures.
fn switched_off(value: Option<&str>) -> bool {
    value.is_some_and(|value| value.trim() == "0")
}

/// The folder of the game, if there is one to read.
fn game_folder(resources: &Resources) -> Option<PathBuf> {
    let asked = std::env::var_os(GAME_ENV).map(PathBuf::from);
    let folder = asked.unwrap_or_else(|| crate::program::paths::game_dir(resources));
    if modtool_features::settings::is_valid_game_folder(&folder) {
        return Some(folder);
    }
    // Said once, not for every editor that is opened.
    static SAID: std::sync::Once = std::sync::Once::new();
    SAID.call_once(|| {
        let folder = folder.display();
        eprintln!("warning: the portraits stay still pictures: the game is not in \"{folder}\"");
    });
    None
}

impl LivePortrait {
    /// Whether that portrait is on show in that control and a frame of it is there.
    pub(crate) fn shows(&self, var: &str, portrait: u32) -> bool {
        self.showing
            .as_ref()
            .is_some_and(|own| own.arrived && own.var == var && own.portrait == portrait)
    }

    /// Show the game's portrait `portrait` in the control `var` from now on, on
    /// `backdrop`. `fallback` is the still picture that the control shows now.
    pub(crate) fn show(
        &mut self,
        form: &NativeForm,
        resources: &Resources,
        var: &str,
        (portrait, fallback): (u32, &'static str),
        backdrop: impl FnOnce((u32, u32)) -> Option<RgbaImage>,
    ) {
        if !self.decided {
            self.decided = true;
            if cfg!(feature = "live-portraits") && switched_on(resources) {
                let assets = resources.assets.clone();
                self.source = game_folder(resources).map(|game| Source { game, assets });
            }
        }
        let Some(size) = form.control_size(var) else {
            return;
        };
        let same = |own: &Showing| own.var == var && own.portrait == portrait && own.size == size;
        let known = self.showing.as_ref().is_some_and(same) || self.refused.contains(&portrait);
        if self.source.is_none() || known {
            return;
        }
        let Some(backdrop) = backdrop(size) else {
            return;
        };
        let Some(shared) = self.started() else {
            return;
        };
        let mut state = shared.state();
        state.number += 1;
        let number = state.number;
        state.frame = None;
        state.wanted = Some(Wanted {
            number,
            portrait,
            size,
            backdrop: Arc::new(backdrop.into_raw()),
        });
        drop(state);
        shared.wake.notify_all();
        self.showing = Some(Showing {
            var: var.to_owned(),
            portrait,
            size,
            number,
            fallback,
            arrived: false,
        });
    }

    /// Show no portrait any more; the thread gives back what it read of it.
    pub(crate) fn stop(&mut self) {
        self.showing = None;
        if let Some(shared) = &self.shared {
            let mut state = shared.state();
            state.number += 1;
            state.wanted = None;
            state.frame = None;
            drop(state);
            shared.watched.store(false, Ordering::SeqCst);
            shared.wake.notify_all();
        }
    }

    /// Once each time the editor's loop comes round: put the newest frame on
    /// the control. Gives the still picture to show again when the portrait
    /// cannot be drawn after all.
    pub(crate) fn tick(&mut self, form: &NativeForm) -> Option<&'static str> {
        let shared = self.shared.clone()?;
        let Some(showing) = self.showing.as_mut() else {
            // The thread may have ended with a word to say.
            let failed = shared.state().failed.take();
            return self.failed(failed, None);
        };
        // Nobody sees the picture of a hidden or minimised window.
        let seen = form.is_visible_var(&showing.var) && unsafe { IsIconic(form.hwnd) } == 0;
        if shared.watched.swap(seen, Ordering::SeqCst) != seen && seen {
            shared.wake.notify_all();
        }
        let (frame, failed) = {
            let mut state = shared.state();
            (state.frame.take(), state.failed.take())
        };
        let (number, fallback) = (showing.number, showing.fallback);
        if let Some(frame) = frame.filter(|frame| frame.number == number && failed.is_none()) {
            let (width, height) = showing.size;
            if let Some(picture) = RgbaImage::from_raw(width, height, frame.pixels) {
                let begins = Instant::now();
                showing.arrived |= form.set_image_rgba(&showing.var, &picture);
                self.spent += begins.elapsed();
                self.frames += 1;
            }
        }
        self.failed(failed, Some((number, fallback)))
    }

    /// Say once why a portrait is not drawn, and give the still picture if it
    /// is the one on show.
    fn failed(
        &mut self,
        failed: Option<(Option<u64>, String)>,
        showing: Option<(u64, &'static str)>,
    ) -> Option<&'static str> {
        let (which, why) = failed?;
        eprintln!("warning: the portrait stays a still picture: {why}");
        if which.is_none() {
            // Nothing can be drawn any more: no further wish is sent.
            self.source = None;
            self.end();
        }
        let (number, fallback) = showing?;
        if which.is_some_and(|which| which != number) {
            return None;
        }
        self.refused
            .extend(self.showing.take().map(|own| own.portrait));
        Some(fallback)
    }

    /// The thread's side of the wishes; starts the thread the first time.
    fn started(&mut self) -> Option<Arc<Shared>> {
        if self.shared.is_none() {
            let shared = Arc::new(Shared::default());
            self.thread = start(shared.clone(), self.source.clone()?);
            if self.thread.is_none() {
                self.source = None;
                return None;
            }
            self.shared = Some(shared);
        }
        self.shared.clone()
    }

    /// Tell the thread to end. Nobody waits for it: it gives back the game and
    /// the graphics card by itself, which takes it some tenths of a second.
    fn end(&mut self) {
        self.showing = None;
        if let Some(shared) = self.shared.take() {
            shared.state().quit = true;
            shared.wake.notify_all();
        }
        drop(self.thread.take());
    }
}

/// For the tests.
#[cfg(test)]
impl LivePortrait {
    /// Decide here, not by settings and environment, where the game is; `None`
    /// is a program that has none.
    pub(crate) fn test_source(&mut self, game: Option<PathBuf>, assets: Option<PathBuf>) {
        self.end();
        self.decided = true;
        self.source = game.map(|game| Source { game, assets });
    }

    /// Whether a thread was started, and whether it has ended. The answer stays
    /// true after the editor is gone.
    pub(crate) fn test_thread(&self) -> Option<impl Fn() -> bool + use<>> {
        let shared = self.shared.clone()?;
        Some(move || shared.over.load(Ordering::SeqCst))
    }
}

impl Drop for LivePortrait {
    fn drop(&mut self) {
        self.end();
    }
}

#[cfg(not(feature = "live-portraits"))]
fn start(_shared: Arc<Shared>, _source: Source) -> Option<JoinHandle<()>> {
    None
}

#[cfg(feature = "live-portraits")]
fn start(shared: Arc<Shared>, source: Source) -> Option<JoinHandle<()>> {
    let thread = std::thread::Builder::new().name("live portrait".into());
    thread.spawn(move || worker::work(&shared, &source)).ok()
}

/// Put a picture without background on its backdrop: both red, green, blue,
/// alpha for every pixel, the picture's colours not multiplied by its alpha.
/// The result is opaque.
fn over(picture: &mut [u8], backdrop: &[u8]) {
    let fronts = picture.as_chunks_mut::<4>().0.iter_mut();
    for (front, back) in fronts.zip(backdrop.as_chunks::<4>().0) {
        let alpha = u32::from(front[3]);
        for channel in 0..3 {
            let mixed =
                u32::from(front[channel]) * alpha + u32::from(back[channel]) * (255 - alpha);
            front[channel] = ((mixed + 127) / 255) as u8;
        }
        front[3] = 255;
    }
}

#[cfg(feature = "live-portraits")]
mod worker {
    use std::collections::HashMap;
    use std::panic::{AssertUnwindSafe, catch_unwind};

    use anno_portrait::assets::{DEFAULT_CAMERA, portraits};
    use anno_portrait::context::{Hidden, find};
    use anno_portrait::{Canvas, Game, Lighting, Portrait, PortraitCam, lighting};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        DispatchMessageW, MSG, PM_REMOVE, PeekMessageW,
    };

    use super::*;

    /// The neutral idle of a portrait; it starts again when it has ended.
    const SEQUENCE: i64 = 10000;
    /// From one frame to the next: 30 frames a second.
    const FRAME: Duration = Duration::from_millis(33);
    /// How long the thread sleeps at a time while there is nothing to draw.
    const IDLE: Duration = Duration::from_millis(200);
    /// The framing of the still pictures of 2022: the game's usual camera for a
    /// picture of 360 by 266, 1.3 times nearer, the top edge kept.
    const ZOOM: f64 = 1.3;
    const SHAPE: f64 = 360.0 / 266.0;
    /// Where the game keeps its list of assets.
    const ASSETS: &str = "data/config/export/main/asset/assets.xml";

    /// Counts this thread among those that draw, as long as it lives.
    struct Counted<'a>(&'a Shared);

    impl<'a> Counted<'a> {
        fn new(shared: &'a Shared) -> Self {
            WORKERS.fetch_add(1, Ordering::SeqCst);
            Self(shared)
        }
    }

    impl Drop for Counted<'_> {
        fn drop(&mut self) {
            WORKERS.fetch_sub(1, Ordering::SeqCst);
            self.0.over.store(true, Ordering::SeqCst);
        }
    }

    /// What a fault that was caught has to say.
    fn told(fault: &(dyn std::any::Any + Send)) -> String {
        let text = fault.downcast_ref::<String>().map(String::as_str);
        let text = text.or(fault.downcast_ref::<&str>().copied());
        format!(
            "a fault inside the drawing code: {}",
            text.unwrap_or("unknown")
        )
    }

    /// One thread at a time has the game and the graphics card: when one
    /// editor closes and the next one opens, the new thread waits until the
    /// old one has given everything back. Two opened games are twice the
    /// memory, and no graphics driver is asked for two contexts at once.
    static TURN: Mutex<()> = Mutex::new(());

    /// The whole life of the thread. No fault leaves it.
    pub(super) fn work(shared: &Shared, source: &Source) {
        let _counted = Counted::new(shared);
        // The thread of the editor before may still be giving back the card.
        let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
        let done = catch_unwind(AssertUnwindSafe(|| run(shared, source)));
        let why = match done {
            Ok(Ok(())) => return,
            Ok(Err(why)) => why,
            Err(fault) => told(&*fault),
        };
        let mut state = shared.state();
        state.frame = None;
        state.failed = Some((None, why));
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

    fn run(shared: &Shared, source: &Source) -> Result<(), String> {
        // An editor that was closed while this thread waited needs nothing.
        if Shared::is_over(&shared.state()) {
            return Ok(());
        }
        let folder = source.game.display();
        let game = Game::open(&source.game)
            .map_err(|why| format!("the game in {folder} cannot be opened: {why}"))?;
        if Shared::is_over(&shared.state()) {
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
        let done = frames(shared, source, &game, &mut canvas);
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

    /// Draw what is wanted until the editor says to end. An error here is one
    /// after which nothing can be drawn any more.
    fn frames(
        shared: &Shared,
        source: &Source,
        game: &Game,
        canvas: &mut Canvas,
    ) -> Result<(), String> {
        let mut files: Option<Result<HashMap<i64, String>, String>> = None;
        // The portrait on the card, the wish it was read for, and since when it plays.
        let mut shown: Option<(u64, Portrait, Instant)> = None;
        // The wish that could not be met.
        let mut refused = None;
        // When the next frame is due. Windows wakes a sleeper only every 15.6
        // ms, so each frame is timed from when the one before was due, not
        // from when it was drawn: late frames are made up for.
        let mut due = Instant::now();
        // The wish that the frame on the card was begun for.
        let mut begun = None;
        loop {
            answer_windows();
            let wanted = {
                let state = shared.state();
                if Shared::is_over(&state) {
                    return Ok(());
                }
                let wanted = state
                    .wanted
                    .clone()
                    .filter(|own| refused != Some(own.number));
                if state.wanted.is_none() {
                    // Only the portrait on show is kept in memory.
                    shown = None;
                }
                let watched = shared.watched.load(Ordering::SeqCst);
                match wanted.filter(|_| watched) {
                    Some(wanted) => wanted,
                    None => {
                        drop(shared.wake.wait_timeout(state, IDLE));
                        continue;
                    }
                }
            };
            if shown.as_ref().is_none_or(|own| own.0 != wanted.number) {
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
                    Ok(portrait) => shown = Some((wanted.number, portrait, Instant::now())),
                    Err(why) => {
                        refused = Some(wanted.number);
                        let mut state = shared.state();
                        if state.number == wanted.number {
                            state.failed = Some((Some(wanted.number), why));
                        }
                        continue;
                    }
                }
            }
            let Some((_, portrait, since)) = shown.as_ref() else {
                continue;
            };
            // The frame that the card was told to draw the last time round is
            // fetched now, when it has long finished it: waiting for the card
            // is what would cost the processor's time.
            let fetched = canvas
                .finish_cut_out()
                .filter(|_| begun == Some(wanted.number));
            let bones = portrait.bones(SEQUENCE, since.elapsed().as_secs_f64());
            canvas.start_cut_out(&bones, [wanted.size.0, wanted.size.1])?;
            begun = Some(wanted.number);
            let fetched = fetched.filter(|pixels| pixels.len() == wanted.backdrop.len());
            let pixels = fetched.map(|mut pixels| {
                over(&mut pixels, &wanted.backdrop);
                pixels
            });
            let mut state = shared.state();
            if state.number == wanted.number {
                let number = wanted.number;
                if let Some(pixels) = pixels {
                    state.frame = Some(Frame { number, pixels });
                }
                // The rest of the frame's time is slept; a new wish ends the sleep.
                let now = Instant::now();
                due = (due + FRAME).max(now);
                let left = due - now;
                if !Shared::is_over(&state) && !left.is_zero() {
                    drop(shared.wake.wait_timeout(state, left));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_lies_on_its_backdrop() {
        // Clear, opaque, and half of a white pixel over black.
        let mut picture = vec![9, 9, 9, 0, 200, 100, 50, 255, 255, 255, 255, 128];
        let backdrop = [10, 20, 30, 255, 1, 2, 3, 255, 0, 0, 0, 255];
        over(&mut picture, &backdrop);
        assert_eq!(
            picture,
            [10, 20, 30, 255, 200, 100, 50, 255, 128, 128, 128, 255]
        );
    }

    #[test]
    fn only_a_zero_switches_the_portraits_off() {
        assert!(switched_off(Some("0")) && switched_off(Some(" 0 ")));
        assert!(!switched_off(None) && !switched_off(Some("1")) && !switched_off(Some("")));
    }

    #[test]
    fn nothing_is_started_before_a_portrait_is_shown() {
        let live = LivePortrait::default();
        assert!(live.shared.is_none() && live.thread.is_none());
        assert!(!live.shows("$BTPARTIMG", 101_825));
    }
}
