//! What all editors of the program share: the newest wish, the newest frame
//! of it, and the one thread that draws.
//!
//! The thread is started when a picture is looked at and none is there. It
//! ends by itself when nothing was there to draw for a while: the opened
//! game, the OpenGL context and the portrait are given back then, and the
//! next picture that is looked at starts a thread again.

use std::path::PathBuf;
use std::sync::atomic::AtomicU64;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use super::picture::Look;

/// How long nothing has to be there to draw until the thread ends by itself.
const IDLE_TIME: Duration = Duration::from_secs(60);

/// Where the thread gets the game from.
#[derive(Clone, PartialEq, Eq)]
pub(super) struct Source {
    pub game: PathBuf,
    /// The unpacked `assets.xml`, if the program has one.
    pub assets: Option<PathBuf>,
}

/// What an editor wants to see.
#[derive(Clone)]
pub(super) struct Wanted {
    /// Which wish this is; frames carry the number of theirs.
    pub number: u64,
    /// The GUID of the game's Portrait asset.
    pub portrait: u32,
    pub size: (u32, u32),
    /// What it is shown before, and how it is framed.
    pub look: Arc<Look>,
}

pub(super) struct Frame {
    pub number: u64,
    pub pixels: Vec<u8>,
}

pub(super) struct State {
    /// Counts the wishes of all editors, also the wish to show nothing.
    pub number: u64,
    /// The newest wish; an older one is not drawn for any more.
    pub wanted: Option<Wanted>,
    /// Whether the editor of the newest wish says that its picture is looked at.
    pub watched: bool,
    /// The newest frame that was not fetched yet.
    pub frame: Option<Frame>,
    /// The wish that could not be met.
    pub failed: Option<u64>,
    /// The game that the wishes are for.
    pub source: Option<Source>,
    /// Which thread draws now, by the number of its start; None: none does.
    pub serving: Option<u64>,
    /// Counts the starts of threads.
    pub runs: u64,
    /// The thread that was started last.
    thread: Option<JoinHandle<()>>,
    /// Set while the program ends: no thread is started, and the one that
    /// draws gives back what it has.
    pub closing: bool,
    /// The game that a thread could not draw from.
    pub broken: Option<Source>,
    /// The portraits of `source` that could not be drawn.
    pub bad: Vec<u32>,
    /// How long nothing has to be there to draw until the thread ends.
    pub idle: Duration,
}

pub(super) struct Hub {
    state: Mutex<State>,
    /// Wakes the thread: a wish, a look at the picture, a fetched frame, the end.
    pub wake: Condvar,
    /// How often the game was opened.
    pub openings: AtomicU64,
}

pub(super) static HUB: Hub = Hub {
    state: Mutex::new(State {
        number: 0,
        wanted: None,
        watched: false,
        frame: None,
        failed: None,
        source: None,
        serving: None,
        runs: 0,
        thread: None,
        closing: false,
        broken: None,
        bad: Vec::new(),
        idle: IDLE_TIME,
    }),
    wake: Condvar::new(),
    openings: AtomicU64::new(0),
};

impl Hub {
    /// A thread that broke down while it held the lock left nothing half done.
    pub fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// What an editor finds when its loop comes round.
pub(super) enum Found {
    Nothing,
    /// The next frame of its wish: red, green, blue, alpha of every pixel.
    Frame(Vec<u8>),
    /// Its wish cannot be met: the still picture is to be shown again.
    Failed,
    /// The editor whose wish came after its own has gone, and nothing is
    /// wanted any more.
    Forgotten,
}

/// Want that portrait from now on, in place of whatever was wanted. Gives the
/// number of the wish; None: it cannot be drawn from there.
pub(super) fn wish(
    source: &Source,
    portrait: u32,
    size: (u32, u32),
    look: Arc<Look>,
) -> Option<u64> {
    let mut state = HUB.state();
    if state.broken.as_ref() == Some(source) {
        return None;
    }
    if state.source.as_ref() != Some(source) {
        // Another game than the one that is open: the thread that has it
        // ends, and what could not be drawn from it is forgotten.
        state.source = Some(source.clone());
        state.serving = None;
        state.bad.clear();
    }
    if state.bad.contains(&portrait) {
        return None;
    }
    state.number += 1;
    let number = state.number;
    state.wanted = Some(Wanted {
        number,
        portrait,
        size,
        look,
    });
    // Whether anybody looks at it, its editor says when its loop comes round.
    (state.watched, state.frame, state.failed) = (false, None, None);
    drop(state);
    HUB.wake.notify_all();
    Some(number)
}

/// Want nothing any more, if that wish is still the newest. A newer one is
/// another editor's and stays.
pub(super) fn withdraw(number: u64) {
    let mut state = HUB.state();
    if state.wanted.as_ref().is_none_or(|own| own.number != number) {
        return;
    }
    state.number += 1;
    (state.wanted, state.watched, state.frame) = (None, false, None);
    drop(state);
    HUB.wake.notify_all();
}

/// Once each time the loop of the editor with that wish comes round: say
/// whether its picture is looked at, and fetch the next frame of it. The
/// first look at a picture starts the thread.
pub(super) fn look(number: u64, seen: bool) -> Found {
    let mut state = HUB.state();
    if state.failed == Some(number) {
        state.failed = None;
        return Found::Failed;
    }
    match state.wanted.as_ref().map(|own| own.number) {
        Some(newest) if newest == number => {}
        // The newest wish wins: this picture stands still.
        Some(_) => return Found::Nothing,
        None => return Found::Forgotten,
    }
    if state.source.is_some() && state.broken == state.source {
        return Found::Failed;
    }
    let changed = std::mem::replace(&mut state.watched, seen) != seen;
    if !seen {
        return Found::Nothing;
    }
    if state.serving.is_none() && !state.closing && !start(&mut state) {
        return Found::Failed;
    }
    let frame = state.frame.take_if(|own| own.number == number);
    drop(state);
    // The thread waits for somebody to look, and for its last frame to be
    // fetched before it draws the next one.
    if changed || frame.is_some() {
        HUB.wake.notify_all();
    }
    frame.map_or(Found::Nothing, |own| Found::Frame(own.pixels))
}

/// Start a thread that draws from `state.source`; false: there is none to be had.
fn start(state: &mut State) -> bool {
    let Some(source) = state.source.clone() else {
        return false;
    };
    state.runs += 1;
    let run = state.runs;
    // The thread before may still be giving back the game and the graphics
    // card; the new one waits for it.
    let before = state.thread.take();
    state.thread = spawn(run, source.clone(), before);
    if state.thread.is_none() {
        state.broken = Some(source);
        return false;
    }
    state.serving = Some(run);
    true
}

#[cfg(not(feature = "live-portraits"))]
fn spawn(_: u64, _: Source, _: Option<JoinHandle<()>>) -> Option<JoinHandle<()>> {
    None
}

#[cfg(feature = "live-portraits")]
fn spawn(run: u64, source: Source, before: Option<JoinHandle<()>>) -> Option<JoinHandle<()>> {
    let thread = std::thread::Builder::new().name("live portrait".into());
    let started = thread.spawn(move || super::worker::work(run, &source, before));
    let said = |why| eprintln!("warning: the portraits stay still pictures: no thread: {why}");
    started.map_err(said).ok()
}

/// The end of the program: tell the thread to end and wait for it, so that
/// it is not cut off in the middle of the graphics driver. After `patience`
/// it is left to itself.
pub(super) fn end(patience: Duration) {
    let mut state = HUB.state();
    state.closing = true;
    let thread = state.thread.take();
    drop(state);
    HUB.wake.notify_all();
    if let Some(thread) = thread {
        let begins = Instant::now();
        while !thread.is_finished() && begins.elapsed() < patience {
            std::thread::sleep(Duration::from_millis(5));
        }
        if thread.is_finished() {
            drop(thread.join());
        }
    }
    // A program that is run again in the same process draws again.
    let mut state = HUB.state();
    (state.closing, state.serving) = (false, None);
}

/// What the thread has done so far, for the tests.
#[cfg(test)]
pub(crate) struct Stats {
    /// Threads that were started.
    pub runs: u64,
    /// Times the game was opened.
    pub openings: u64,
    /// Whether a thread is there: one that draws or waits for something to
    /// draw, or one that is still giving back what it had.
    pub alive: bool,
    /// The priority that Windows gives the thread, if there is one.
    pub priority: Option<i32>,
}

#[cfg(test)]
pub(crate) fn test_stats() -> Stats {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::System::Threading::GetThreadPriority;
    let state = HUB.state();
    let thread = state.thread.as_ref();
    let thread = thread.filter(|thread| !thread.is_finished());
    Stats {
        runs: state.runs,
        openings: HUB.openings.load(std::sync::atomic::Ordering::SeqCst),
        alive: thread.is_some(),
        // SAFETY: the handle is the thread's for as long as `state` holds it.
        priority: thread.map(|thread| unsafe { GetThreadPriority(thread.as_raw_handle()) }),
    }
}

/// The processor time that the thread has used so far: in seconds as Windows
/// counts them, and in cycles of the processor. None: there is no thread.
#[cfg(test)]
pub(crate) fn test_thread_cost() -> Option<(f64, u64)> {
    use super::measure::{thread_cycles, thread_seconds};
    use std::os::windows::io::AsRawHandle;
    let state = HUB.state();
    let thread = state.thread.as_ref()?.as_raw_handle();
    Some((thread_seconds(thread), thread_cycles(thread)))
}

/// The number that Windows gives the thread, if there is one.
#[cfg(test)]
pub(crate) fn test_thread_id() -> Option<u32> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::System::Threading::GetThreadId;
    let state = HUB.state();
    let thread = state.thread.as_ref()?.as_raw_handle();
    // SAFETY: the handle is the thread's for as long as `state` holds it.
    Some(unsafe { GetThreadId(thread) })
}

/// Where the time of the thread goes, for the test that measures it: the
/// nanoseconds that passed during each part of a frame, and the frames.
#[cfg(test)]
pub(crate) static SPENT: [AtomicU64; 5] = [const { AtomicU64::new(0) }; 5];

/// The cycles of the processor that the thread ran during each part of a
/// frame: what a part costs, where `SPENT` is how long it lasted. A thread
/// that waits for the card, or for its turn on a busy computer, lets time
/// pass without running.
#[cfg(test)]
pub(crate) static WORKED: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];

#[cfg(test)]
pub(crate) fn test_worked() -> [u64; 4] {
    [0, 1, 2, 3].map(|part| WORKED[part].load(std::sync::atomic::Ordering::Relaxed))
}

/// How the thread started, for the test that prints it: each step that it
/// has done, when, and the megabytes that the program had in memory then.
#[cfg(test)]
pub(crate) static STEPS: Mutex<Vec<(&'static str, Instant, f64)>> = Mutex::new(Vec::new());

#[cfg(test)]
pub(crate) fn test_steps() -> Vec<(&'static str, Instant, f64)> {
    STEPS.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

/// The parts of a frame that `SPENT` counts, and the count of frames.
#[cfg(test)]
pub(crate) const PARTS: [&str; 4] = [
    "fetching the picture from the card",
    "the bones",
    "telling the card to draw",
    "the backdrop",
];

#[cfg(test)]
pub(crate) fn test_spent() -> [u64; 5] {
    [0, 1, 2, 3, 4].map(|part| SPENT[part].load(std::sync::atomic::Ordering::Relaxed))
}

/// How long nothing has to be there to draw until the thread ends by itself.
#[cfg(test)]
pub(crate) fn test_idle_time(time: Duration) {
    HUB.state().idle = time;
}

/// The thread is one for the whole program, so the tests that count what it
/// does run one at a time, each from a thread that is not there.
#[cfg(test)]
pub(crate) struct Alone {
    _turn: MutexGuard<'static, ()>,
}

#[cfg(test)]
pub(crate) fn test_alone() -> Alone {
    static TURN: Mutex<()> = Mutex::new(());
    let turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    test_reset();
    // No window of a test is ever in front; the tests say that theirs is.
    super::front::said::set(super::front::said::Front::This);
    Alone { _turn: turn }
}

#[cfg(test)]
impl Drop for Alone {
    fn drop(&mut self) {
        // No test leaves a thread, or its own idle time, to the next one.
        test_reset();
    }
}

/// End the thread and forget what it found out, so that a test begins anew.
#[cfg(test)]
fn test_reset() {
    end(Duration::from_secs(30));
    let mut state = HUB.state();
    (state.wanted, state.frame, state.failed) = (None, None, None);
    (state.source, state.broken, state.watched) = (None, None, false);
    state.bad.clear();
    state.idle = IDLE_TIME;
    STEPS.lock().unwrap_or_else(PoisonError::into_inner).clear();
    super::front::said::set(super::front::said::Front::Windows);
}
