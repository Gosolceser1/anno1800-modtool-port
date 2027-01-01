//! What the live portraits cost, for the tests that print it.
//!
//! Processor time is read in two ways. Windows' own seconds are counted at
//! the ticks of its clock, 64 a second: a thread that wakes up with a tick
//! and sleeps again before the next one, as both threads of a live portrait
//! do, is mostly missed by them. The processor's count of the cycles that a
//! thread has run misses nothing.

use std::sync::OnceLock;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{FILETIME, HANDLE};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentThread, GetProcessTimes, GetThreadTimes,
};

#[link(name = "kernel32")]
unsafe extern "system" {
    fn QueryThreadCycleTime(thread: HANDLE, cycles: *mut u64) -> i32;
    fn QueryProcessCycleTime(process: HANDLE, cycles: *mut u64) -> i32;
    fn K32GetProcessMemoryInfo(process: HANDLE, counters: *mut Counters, size: u32) -> i32;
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
