//! The work of the style report on many files at once. A file at which the program itself fails is
//! left out and told by name: what was measured without it is not whole.
use std::collections::BTreeSet;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Mutex, PoisonError};

/// The files at which the program failed.
pub type Failed = BTreeSet<String>;

/// What *of* finds for each of *all*, on so many cores at *most*. None: nothing, or it *failed*.
pub fn each<T: Send>(
    all: &BTreeSet<&String>,
    most: usize,
    of: impl Fn(&str) -> Option<T> + Sync,
    failed: &mut Failed,
) -> Vec<(String, Option<T>)> {
    let next = Mutex::new(all.iter());
    let lost = Mutex::new(Failed::new());
    let works = || {
        let mut found = Vec::new();
        loop {
            let own = next.lock().unwrap_or_else(PoisonError::into_inner).next();
            let Some(own) = own else { return found };
            // What it shares are lists of what was read, whole or not there at all.
            let done = catch_unwind(AssertUnwindSafe(|| of(own))).unwrap_or_else(|_| {
                lost.lock().unwrap_or_else(PoisonError::into_inner).insert((*own).clone());
                None
            });
            found.push(((*own).clone(), done));
        }
    };
    let cores = std::thread::available_parallelism().map_or(1, usize::from).min(most);
    let found = std::thread::scope(|own| {
        let all: Vec<_> = (0..cores).map(|_| own.spawn(works)).collect();
        // Nothing else in there can fail; if it does, so does the whole report.
        let whole = |own: std::thread::ScopedJoinHandle<'_, Vec<_>>| {
            own.join().unwrap_or_else(|why| std::panic::resume_unwind(why))
        };
        all.into_iter().flat_map(whole).collect()
    });
    failed.append(&mut lost.into_inner().unwrap_or_else(PoisonError::into_inner));
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_that_fails_is_told_and_the_others_are_there() {
        let all: Vec<String> = (0..40).map(|own| format!("{own:02}")).collect();
        let of = |own: &str| match own {
            "07" | "31" => panic!("tried"),
            "08" => None,
            own => own.parse::<usize>().ok(),
        };
        let mut failed = Failed::new();
        let mut found = each(&all.iter().collect(), 4, of, &mut failed);
        found.sort();
        assert_eq!(failed.iter().map(String::as_str).collect::<Vec<_>>(), ["07", "31"]);
        assert_eq!(found.len(), 40);
        let nothing: Vec<&str> =
            found.iter().filter(|own| own.1.is_none()).map(|own| own.0.as_str()).collect();
        assert_eq!(nothing, ["07", "08", "31"]);
    }
}
