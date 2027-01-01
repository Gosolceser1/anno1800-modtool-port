//! What the live portraits cost, for the tests that print it.
//!
//! Processor time is read in two ways. Windows' own seconds are counted at
//! the ticks of its clock, 64 a second: a thread that wakes up with a tick
//! and sleeps again before the next one, as both threads of a live portrait
//! do, is mostly missed by them. The processor's count of the cycles that a
//! thread has run misses nothing.

use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{CloseHandle, FILETIME, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::System::LibraryLoader::{
    GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
    GetModuleFileNameW, GetModuleHandleExW,
};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentProcessId, GetCurrentThread, GetCurrentThreadId, GetProcessTimes,
    GetThreadTimes, OpenThread, THREAD_QUERY_INFORMATION,
};

use super::hub::{PARTS, test_spent, test_steps, test_thread_cost, test_thread_id, test_worked};

/// An entry of Windows' list of threads.
#[repr(C)]
#[derive(Default)]
struct Listed {
    size: u32,
    usage: u32,
    thread: u32,
    process: u32,
    priority: i32,
    change: i32,
    flags: u32,
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn QueryThreadCycleTime(thread: HANDLE, cycles: *mut u64) -> i32;
    fn QueryProcessCycleTime(process: HANDLE, cycles: *mut u64) -> i32;
    fn K32GetProcessMemoryInfo(process: HANDLE, counters: *mut Counters, size: u32) -> i32;
    fn CreateToolhelp32Snapshot(what: u32, process: u32) -> HANDLE;
    fn Thread32First(list: HANDLE, entry: *mut Listed) -> i32;
    fn Thread32Next(list: HANDLE, entry: *mut Listed) -> i32;
}

#[link(name = "ntdll")]
unsafe extern "system" {
    fn NtQueryInformationThread(
        thread: HANDLE,
        what: u32,
        into: *mut c_void,
        size: u32,
        written: *mut u32,
    ) -> i32;
}

/// Kernel and user time together, in seconds.
fn seconds(times: &[FILETIME; 4]) -> f64 {
    let ticks =
        |time: FILETIME| (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime);
    (ticks(times[2]) + ticks(times[3])) as f64 / 1e7
}

/// The seconds of processor time that this process has used so far, as
/// Windows counts them.
pub(crate) fn process_seconds() -> f64 {
    let mut times = [FILETIME::default(); 4];
    let [made, ended, kernel, user] = &mut times;
    unsafe { GetProcessTimes(GetCurrentProcess(), made, ended, kernel, user) };
    seconds(&times)
}

/// The same of one thread.
pub(crate) fn thread_seconds(thread: HANDLE) -> f64 {
    let mut times = [FILETIME::default(); 4];
    let [made, ended, kernel, user] = &mut times;
    unsafe { GetThreadTimes(thread, made, ended, kernel, user) };
    seconds(&times)
}

/// The cycles of the processor that all threads of this process have run.
pub(crate) fn process_cycles() -> u64 {
    let mut cycles = 0;
    unsafe { QueryProcessCycleTime(GetCurrentProcess(), &mut cycles) };
    cycles
}

/// The same of one thread.
pub(crate) fn thread_cycles(thread: HANDLE) -> u64 {
    let mut cycles = 0;
    unsafe { QueryThreadCycleTime(thread, &mut cycles) };
    cycles
}

/// The handle of the thread that asks, for the two functions above.
pub(crate) fn this_thread() -> HANDLE {
    unsafe { GetCurrentThread() }
}

/// How many of those cycles the processor counts in a second. It counts them
/// all the time and at one speed, whatever the processor does.
pub(crate) fn cycles_a_second() -> f64 {
    static FOUND: OnceLock<f64> = OnceLock::new();
    *FOUND.get_or_init(|| {
        let count = || unsafe { core::arch::x86_64::_rdtsc() };
        let (begins, from) = (Instant::now(), count());
        std::thread::sleep(Duration::from_millis(250));
        let counted = count() - from;
        counted as f64 / begins.elapsed().as_secs_f64()
    })
}

#[repr(C)]
#[derive(Default)]
struct Counters {
    size: u32,
    faults: u32,
    peak_working_set: usize,
    working_set: usize,
    rest: [usize; 6],
}

/// The megabytes of this process that are in memory now, and the most that
/// ever were.
pub(crate) fn memory_megabytes() -> (f64, f64) {
    let mut own = Counters {
        size: size_of::<Counters>() as u32,
        ..Counters::default()
    };
    unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut own, own.size) };
    let megabytes = |bytes: usize| bytes as f64 / 1_048_576.0;
    (megabytes(own.working_set), megabytes(own.peak_working_set))
}

/// How the thread that draws started: each step that it did, how long after
/// its first one, and what the program had in memory then.
pub(crate) fn start_told() -> String {
    let steps = test_steps();
    let Some(&(_, begun, _)) = steps.first() else {
        return "no thread was started".to_owned();
    };
    let told = |(step, at, memory): &(&str, Instant, f64)| {
        let after = at.duration_since(begun).as_secs_f64();
        format!("{step} after {after:.2} s with {memory:.0} MB")
    };
    steps.iter().map(told).collect::<Vec<_>>().join("; ")
}

/// The file, without its folder, of the code at which a thread was started:
/// it tells whose thread it is. Empty: Windows does not say.
fn started_in(thread: HANDLE) -> String {
    // "ThreadQuerySetWin32StartAddress"
    const START: u32 = 9;
    let mut address: *mut c_void = std::ptr::null_mut();
    let mut module: windows_sys::Win32::Foundation::HMODULE = std::ptr::null_mut();
    let mut name = [0_u16; 520];
    // SAFETY: Windows writes one address, one handle that is not counted,
    // and at most as many signs as `name` has.
    let length = unsafe {
        let size = size_of::<*mut c_void>() as u32;
        let into = (&raw mut address).cast();
        if NtQueryInformationThread(thread, START, into, size, std::ptr::null_mut()) != 0 {
            return String::new();
        }
        let flags =
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT;
        if GetModuleHandleExW(flags, address.cast(), &mut module) == 0 {
            return String::new();
        }
        GetModuleFileNameW(module, name.as_mut_ptr(), name.len() as u32) as usize
    };
    let path = String::from_utf16_lossy(&name[..length.min(name.len())]);
    let file = path.rsplit(['\\', '/']).next().unwrap_or_default();
    file.to_owned()
}

/// Every thread of this process by its number: the cycles of the processor
/// that it has run, and where it was started.
fn threads() -> HashMap<u32, (u64, String)> {
    // "TH32CS_SNAPTHREAD"
    const THREADS: u32 = 4;
    let mut found = HashMap::new();
    // SAFETY: the list is made, read entry by entry into a struct that says
    // its own size, and closed here; so is each thread's handle.
    unsafe {
        let list = CreateToolhelp32Snapshot(THREADS, 0);
        if list == INVALID_HANDLE_VALUE {
            return found;
        }
        let mut entry = Listed {
            size: size_of::<Listed>() as u32,
            ..Listed::default()
        };
        let mut more = Thread32First(list, &mut entry);
        while more != 0 {
            if entry.process == GetCurrentProcessId() {
                let thread = OpenThread(THREAD_QUERY_INFORMATION, 0, entry.thread);
                if !thread.is_null() {
                    found.insert(entry.thread, (thread_cycles(thread), started_in(thread)));
                    CloseHandle(thread);
                }
            }
            more = Thread32Next(list, &mut entry);
        }
        CloseHandle(list);
    }
    found
}

/// What a stretch of an editor's own loop cost.
pub(crate) struct Cost {
    /// The whole process in percent of one processor: by the processor's
    /// count of cycles, and as Windows counts seconds.
    process: (f64, f64),
    /// Of that, by cycles: the thread that draws and the editor's own.
    worker: f64,
    editor: f64,
    /// Frames put on the control in a second.
    frames: f64,
    /// Milliseconds of a frame on the thread that draws, for each of `PARTS`:
    /// how long it lasted, and how long the thread ran for it.
    parts: [(f64, f64); 4],
    /// Milliseconds that the editor needed to put a frame on the control.
    put: f64,
    /// The other threads that ran most, in percent of one processor, with
    /// the file whose code started each.
    others: Vec<(f64, String)>,
}

impl Cost {
    /// Run the loop of an editor for `long` and say what it cost: `tick` is
    /// what the loop does for the portrait each time round, and `counted`
    /// gives the frames that the editor has put on its control so far and
    /// the time which that took.
    pub(crate) fn of<Editor>(
        editor: &mut Editor,
        long: Duration,
        tick: impl Fn(&mut Editor),
        counted: impl Fn(&mut Editor) -> (u64, Duration),
    ) -> Self {
        let rate = cycles_a_second();
        let worker = || test_thread_cost().map_or(0, |cost| cost.1);
        let all_before = threads();
        let before = (process_cycles(), process_seconds(), worker());
        let (own, put, spent) = (thread_cycles(this_thread()), counted(editor), test_spent());
        let worked = test_worked();
        let begins = Instant::now();
        while begins.elapsed() < long {
            tick(editor);
            // As long as the loops of the editors wait for what the user does.
            crate::ui::native::pump_messages(15);
        }
        let took = begins.elapsed().as_secs_f64();
        let percent = |cycles: u64| cycles as f64 / rate * 100.0 / took;
        let frames = counted(editor).0 - put.0;
        let drawn = (test_spent()[4] - spent[4]).max(1) as f64;
        // The two threads of a portrait are told apart from the others.
        // SAFETY: a thread may always ask for its own number.
        let known = [Some(unsafe { GetCurrentThreadId() }), test_thread_id()];
        let mut others: Vec<(f64, String)> = threads()
            .into_iter()
            .filter(|(thread, _)| !known.contains(&Some(*thread)))
            .map(|(thread, (cycles, file))| {
                let ran = cycles - all_before.get(&thread).map_or(0, |before| before.0);
                (percent(ran), file)
            })
            .collect();
        others.sort_by(|one, other| other.0.total_cmp(&one.0));
        others.truncate(3);
        Self {
            process: (
                percent(process_cycles() - before.0),
                (process_seconds() - before.1) * 100.0 / took,
            ),
            worker: percent(worker().saturating_sub(before.2)),
            editor: percent(thread_cycles(this_thread()) - own),
            frames: frames as f64 / took,
            parts: [0, 1, 2, 3].map(|part| {
                let lasted = (test_spent()[part] - spent[part]) as f64 / 1e6;
                let ran = (test_worked()[part] - worked[part]) as f64 / rate * 1000.0;
                (lasted / drawn, ran / drawn)
            }),
            put: (counted(editor).1 - put.1).as_secs_f64() * 1000.0 / frames.max(1) as f64,
            others,
        }
    }
}

impl std::fmt::Display for Cost {
    fn fmt(&self, text: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Cost {
            process,
            worker,
            editor,
            frames,
            parts,
            put,
            others,
        } = self;
        write!(
            text,
            "{:.2} % of one processor ({:.2} % as Windows counts it): {worker:.2} % the thread \
             that draws, {editor:.2} % the editor's thread, {:.2} % other threads; {frames:.1} \
             frames a second",
            process.0,
            process.1,
            process.0 - worker - editor
        )?;
        if *frames > 0.0 {
            write!(text, "; a frame took")?;
            for (part, (lasted, ran)) in PARTS.iter().zip(parts) {
                write!(
                    text,
                    " {lasted:.3} ms ({ran:.3} ms of the processor) for {part},"
                )?;
            }
            write!(text, " and {put:.3} ms to put it on the control")?;
        }
        write!(text, "; the other threads that ran most:")?;
        for (share, file) in others {
            write!(text, " {share:.2} % one of {file},")?;
        }
        Ok(())
    }
}
