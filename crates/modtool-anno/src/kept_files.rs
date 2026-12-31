//! Files that every search reads: evaluated once and kept until they change.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::SystemTime;

use crate::progress::parallel;

/// Size and time of a file, to notice changes.
type Stamp = (u64, SystemTime);
type Files<T> = HashMap<PathBuf, (Stamp, Arc<T>)>;
/// What a file says, or why it cannot be read.
pub type Content<T> = Result<Arc<T>, String>;

/// Contents of files of one kind.
pub struct KeptFiles<T> {
    files: Mutex<Option<Files<T>>>,
}

impl<T: Send + Sync> KeptFiles<T> {
    #[expect(clippy::new_without_default, reason = "only used for statics")]
    pub const fn new() -> Self {
        Self {
            files: Mutex::new(None),
        }
    }

    /// The contents of `paths` in their order. `status` gets the number of
    /// files that are ready; it is not called when nothing has to be read.
    pub fn get(
        &self,
        paths: &[PathBuf],
        mut status: impl FnMut(usize),
        read: impl Fn(&Path) -> Result<T, String> + Sync,
    ) -> Vec<Content<T>> {
        let stamps: Vec<_> = paths.iter().map(|path| stamp(path)).collect();
        let mut contents: Vec<Option<Content<T>>> = {
            let files = self.files.lock().unwrap_or_else(PoisonError::into_inner);
            let kept = |(path, stamp): (&PathBuf, &Option<Stamp>)| {
                let (known, content) = files.as_ref()?.get(path)?;
                (Some(*known) == *stamp).then(|| Ok(content.clone()))
            };
            paths.iter().zip(&stamps).map(kept).collect()
        };
        let missing: Vec<usize> = (0..paths.len())
            .filter(|&index| contents[index].is_none())
            .collect();
        if !missing.is_empty() {
            let ready = paths.len() - missing.len();
            let new = parallel(
                &missing,
                |done| status(ready + done),
                |&index| read(&paths[index]).map(Arc::new),
            );
            let mut files = self.files.lock().unwrap_or_else(PoisonError::into_inner);
            let files = files.get_or_insert_default();
            for (index, content) in missing.into_iter().zip(new) {
                if let (Ok(content), Some(stamp)) = (&content, stamps[index]) {
                    files.insert(paths[index].clone(), (stamp, content.clone()));
                }
                contents[index] = Some(content);
            }
        }
        contents.into_iter().flatten().collect()
    }
}

fn stamp(path: &Path) -> Option<Stamp> {
    let data = fs::metadata(path).ok()?;
    Some((data.len(), data.modified().ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_read_again_only_after_a_change() {
        let dir = tempfile::tempdir().unwrap();
        let paths = ["a", "b", "none"].map(|name| dir.path().join(name));
        fs::write(&paths[0], "1").unwrap();
        fs::write(&paths[1], "2").unwrap();
        let kept = KeptFiles::new();
        let get = || {
            let read = Mutex::new(Vec::new());
            let contents = kept.get(
                &paths,
                |_| {},
                |path| {
                    read.lock().unwrap().push(path.to_owned());
                    fs::read_to_string(path).map_err(|_| "missing".to_owned())
                },
            );
            let texts: Vec<_> = contents
                .into_iter()
                .map(|content| content.map_or_else(|error| error, |text| text.to_string()))
                .collect();
            let mut read = read.into_inner().unwrap();
            read.sort();
            (texts, read)
        };
        assert_eq!(
            get(),
            (
                vec!["1".into(), "2".into(), "missing".into()],
                paths.to_vec()
            )
        );
        assert_eq!(get().1, [paths[2].clone()]);
        fs::write(&paths[1], "345").unwrap();
        assert_eq!(
            get(),
            (
                vec!["1".into(), "345".into(), "missing".into()],
                paths[1..].to_vec()
            )
        );
    }
}
