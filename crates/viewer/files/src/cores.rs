//! Work that all cores of the processor share.

/// What *work* gives for 0 to *count*, in that order, done by all cores.
pub(crate) fn shared<T: Send>(count: usize, work: impl Fn(usize) -> T + Sync) -> Vec<T> {
    let cores = std::thread::available_parallelism().map_or(1, usize::from).min(count).max(1);
    let part = |core: usize| (core * count / cores)..((core + 1) * count / cores);
    std::thread::scope(|scope| {
        let work = &work;
        let parts: Vec<_> = (0..cores)
            .map(|core| scope.spawn(move || part(core).map(work).collect::<Vec<T>>()))
            .collect();
        parts
            .into_iter()
            .flat_map(|own| own.join().unwrap_or_else(|own| std::panic::resume_unwind(own)))
            .collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_cores_find_comes_back_in_order() {
        assert_eq!(shared(20, |at| at), (0..20).collect::<Vec<_>>());
        assert!(shared(0, |at| at).is_empty());
    }
}
