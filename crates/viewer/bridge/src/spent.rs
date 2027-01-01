//! How long the calls into this library took, for the line of times over the picture. Each
//! library has a count of its own, over all threads and interpreters that call it.
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::time::Instant;

static COUNTS: AtomicBool = AtomicBool::new(false);
static NANOSECONDS: AtomicU64 = AtomicU64::new(0);

/// Adds the time until it goes, also when an error ends the work.
struct Since(Instant);

impl Drop for Since {
    fn drop(&mut self) {
        NANOSECONDS.fetch_add(self.0.elapsed().as_nanos() as u64, Relaxed);
    }
}

/// Do *work*, on the clock while somebody wants to know.
pub fn counted<T>(work: impl FnOnce() -> T) -> T {
    let _since = COUNTS.load(Relaxed).then(|| Since(Instant::now()));
    work()
}

/// Count from now on, or no more: the nanoseconds of all calls that were counted so far.
#[unsafe(no_mangle)]
pub extern "C" fn anno_spent(counts: bool) -> u64 {
    COUNTS.store(counts, Relaxed);
    NANOSECONDS.load(Relaxed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{thread::sleep, time::Duration};

    #[test]
    fn it_counts_only_while_it_is_asked_to() {
        let before = anno_spent(true);
        assert_eq!(counted(|| 7), 7);
        counted(|| sleep(Duration::from_millis(5)));
        let after = anno_spent(false);
        assert!(after - before >= 5_000_000);
    }
}
