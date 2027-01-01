//! Work that is done for one block after the other, by all cores of the processor.
use std::sync::atomic::{AtomicUsize, Ordering};

/// So many corners are looked at by one core sooner than others are asked.
const FEW: usize = 100_000;

/// What *makes* finds for each number below *count*, by all cores where there are *many* corners to look at.
pub fn each_of<T: Send, F: FnMut(usize) -> T>(
    count: usize,
    many: usize,
    makes: impl Fn() -> F + Sync,
) -> Vec<T> {
    let cores = std::thread::available_parallelism().map_or(1, usize::from).min(count);
    if many < FEW || cores < 2 {
        return (0..count).map(makes()).collect();
    }
    let next = AtomicUsize::new(0);
    let works = || {
        let mut find = makes();
        let taken = std::iter::from_fn(|| {
            Some(next.fetch_add(1, Ordering::Relaxed)).filter(|&at| at < count)
        });
        taken.map(|at| (at, find(at))).collect::<Vec<_>>()
    };
    let mut found: Vec<(usize, T)> = std::thread::scope(|scope| {
        let all: Vec<_> = (0..cores).map(|_| scope.spawn(works)).collect();
        all.into_iter().flat_map(|own| own.join().expect("no corner ends the program")).collect()
    });
    found.sort_unstable_by_key(|own| own.0);
    found.into_iter().map(|own| own.1).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_cores_find_what_one_finds_in_the_same_order() {
        let makes = || {
            let mut buffer = Vec::new(); // each core has one of its own
            move |at: usize| {
                buffer.clear();
                buffer.extend(0..at);
                buffer.len() * at
            }
        };
        let one = each_of(1000, 0, makes);
        assert_eq!(one, each_of(1000, FEW, makes));
        assert_eq!(one[31], 961);
        assert!(each_of(0, FEW, makes).is_empty());
    }
}
