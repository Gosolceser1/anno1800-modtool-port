//! Live status of long steps (`outputFixer` of AssetSplit, `statusOut` of
//! CreateCache). The original programs wrote it to `bin\fixer.txt` and
//! `bin\cc.txt`; here the caller listens directly.

use std::cell::RefCell;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

/// How far a step is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Progress {
    /// `"ModTool: "` or `"Anno 1800: "` while mod folders are read.
    pub owner: String,
    pub message: String,
    pub current: usize,
    pub total: usize,
}

type Listener = Box<dyn FnMut(Progress)>;

thread_local! {
    static LISTENER: RefCell<Option<Listener>> = const { RefCell::new(None) };
}

/// Run `work` and pass every status it reports on this thread to `listener`.
pub fn with_listener<T>(listener: impl FnMut(Progress) + 'static, work: impl FnOnce() -> T) -> T {
    /// Removes the listener even when `work` panics.
    struct Reset;
    impl Drop for Reset {
        fn drop(&mut self) {
            LISTENER.with_borrow_mut(|slot| *slot = None);
        }
    }
    LISTENER.with_borrow_mut(|slot| *slot = Some(Box::new(listener)));
    let _reset = Reset;
    work()
}

/// Tell the listener of this thread how far the work is.
pub fn report(owner: &str, message: &str, current: usize, total: usize) {
    LISTENER.with_borrow_mut(|slot| {
        if let Some(listener) = slot {
            listener(Progress {
                owner: owner.to_owned(),
                message: message.to_owned(),
                current,
                total,
            });
        }
    });
}

/// Run `work` for every item on all processor cores. The results keep the
/// order of the items. `status` runs on the calling thread and gets the number
/// of finished items.
pub fn parallel<T: Sync, R: Send>(
    items: &[T],
    mut status: impl FnMut(usize),
    work: impl Fn(&T) -> R + Sync,
) -> Vec<R> {
    let next = AtomicUsize::new(0);
    let done = AtomicUsize::new(0);
    let cores = std::thread::available_parallelism().map_or(4, usize::from);
    status(0);
    let mut results: Vec<(usize, R)> = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..cores.min(items.len()))
            .map(|_| {
                scope.spawn(|| {
                    let mut results = Vec::new();
                    loop {
                        let index = next.fetch_add(1, Ordering::Relaxed);
                        let Some(item) = items.get(index) else {
                            return results;
                        };
                        results.push((index, work(item)));
                        done.fetch_add(1, Ordering::Relaxed);
                    }
                })
            })
            .collect();
        while workers.iter().any(|worker| !worker.is_finished()) {
            std::thread::sleep(Duration::from_millis(5));
            status(done.load(Ordering::Relaxed));
        }
        workers
            .into_iter()
            .flat_map(|worker| {
                worker
                    .join()
                    .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
            })
            .collect()
    });
    results.sort_unstable_by_key(|(index, _)| *index);
    results.into_iter().map(|(_, result)| result).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parallel_keeps_the_order_and_counts_every_item() {
        let items: Vec<usize> = (0..500).collect();
        let mut last = 0;
        let doubled = parallel(&items, |done| last = done, |item| item * 2);
        assert_eq!(
            doubled,
            items.iter().map(|item| item * 2).collect::<Vec<_>>()
        );
        assert!(last <= items.len());
        assert!(parallel(&[] as &[usize], |_| {}, |item| *item).is_empty());
    }
}
