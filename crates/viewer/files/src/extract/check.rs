//! Whether a folder that was extracted is as the game: every byte is compared.
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use super::place::check as fits;
use super::{Choice, Progress, find};
use crate::archive;
use crate::game::Game;
use crate::inspect::Differs;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Checked {
    /// So many files of the game should be there.
    pub expected: usize,
    /// Files that are the same as in the game.
    pub same: usize,
    pub missing: Vec<String>,
    /// With the size in the game, then that in the folder.
    pub different: Vec<Differs>,
    /// The name of a file of the game that could not be read, and why.
    pub unread: Vec<(String, String)>,
    pub is_stopped: bool,
}

impl Checked {
    pub fn is_clean(&self) -> bool {
        self.missing.is_empty()
            && self.different.is_empty()
            && self.unread.is_empty()
            && !self.is_stopped
    }
}

/// Where the file *name* of the game is in *folder*; None: no file can have that name.
fn place(folder: &Path, name: &str) -> Option<PathBuf> {
    fits(name).ok()?;
    Some(name.split(['/', '\\']).fold(folder.to_path_buf(), |path, part| path.join(part)))
}

/// Compare what *choice* takes with the files in *folder*, by their names and sizes alone when it *is_quick*. *told* is
/// called from several threads.
pub fn check(
    game: &Game,
    folder: &Path,
    (choice, is_quick): (&Choice, bool),
    stop: &AtomicBool,
    told: impl Fn(Progress) + Sync,
) -> Result<Checked, String> {
    if !folder.is_dir() {
        return Err(format!("{}: there is no such folder", folder.display()));
    }
    let mut found = Checked::default();
    let unread = game.unread().iter().filter(|own| choice.wants_archive(&own.name));
    found.unread.extend(unread.map(|own| (own.name.clone(), own.told())));
    let files = find(game, choice).files;
    found.expected = files.len();
    // Only what has the right size has to be unpacked.
    let sizes = archive::each(&files, |file| {
        let about = fs::metadata(place(folder, choice.short(&file.entry.name))?).ok()?;
        about.is_file().then_some(about.len())
    });
    let mut alike = Vec::new();
    for (file, size) in files.into_iter().zip(sizes) {
        match size {
            None => found.missing.push(file.entry.name.clone()),
            Some(size) if size != file.entry.size => {
                let (name, sizes) = (file.entry.name.clone(), [file.entry.size, size]);
                found.different.push(Differs { name, sizes });
            }
            Some(_) => alike.push(file),
        }
    }
    if is_quick {
        found.same = alike.len();
        found.different.sort_unstable();
        return Ok(found);
    }
    let progress = Mutex::new(Progress { all: alike.len(), ..Progress::default() });
    let compare = |file: &archive::Live, bytes: &[u8]| {
        let own = place(folder, choice.short(&file.entry.name)).ok_or("no such name".to_string());
        let is = own
            .and_then(|own| fs::read(own).map_err(|why| why.to_string()))
            .map(|own| own == bytes);
        let mut own = progress.lock().unwrap_or_else(|own| own.into_inner());
        own.done += 1;
        own.bytes += bytes.len() as u64;
        told(*own);
        is
    };
    let results = archive::with_bytes_until(stop, &alike, compare);
    found.is_stopped = stop.load(Ordering::Relaxed);
    for (file, result) in alike.iter().zip(results) {
        let name = file.entry.name.clone();
        match result {
            Ok(Ok(true)) => found.same += 1,
            Ok(Ok(false)) => found.different.push(Differs { name, sizes: [file.entry.size; 2] }),
            Ok(Err(problem)) => found.unread.push((name, problem)),
            Err(problem) if problem.ends_with(": stopped") => {}
            Err(problem) => found.unread.push((name, problem)),
        }
    }
    found.different.sort_unstable();
    Ok(found)
}
