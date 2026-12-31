//! The models and textures of the game, 22 GB in 60 000 files.
//!
//! The original unpacks them all before its first window (43862). Here the first start only notes
//! them in [`LIST`]; a thread in the background unpacks them later, and [`fetch`] unpacks what is
//! needed at once. In the end the folder `modgraphics` holds the same files.

use std::collections::HashMap;
use std::fs;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};

use modtool_anno::progress::parallel;
use modtool_core::path::SafeRelativePath;
use modtool_formats::game::LatestEntry;
use modtool_formats::rda::{RdaArchive, RdaReader};
use windows_sys::Win32::System::Threading::{
    GetCurrentThread, SetThreadPriority, THREAD_MODE_BACKGROUND_BEGIN,
};

/// In `modgraphics`: `archive|entry|path` of every file. It is there until all are unpacked.
const LIST: &str = "not_unpacked.txt";
/// Neighbouring files often share one packed block of the archive.
const NEIGHBOURS: usize = 32;

static STORE: Mutex<Option<Arc<Store>>> = Mutex::new(None);

struct GameFile {
    archive: String,
    entry: usize,
    path: String,
    /// The path in small letters; the list is sorted by it.
    key: String,
}

#[derive(Clone, Copy, PartialEq)]
enum State {
    Packed,
    Busy,
    Done,
}

struct Store {
    /// `modgraphics`
    folder: PathBuf,
    maindata: PathBuf,
    files: Vec<GameFile>,
    states: Mutex<Vec<State>>,
    finished: Condvar,
    archives: Mutex<HashMap<String, Arc<RdaArchive>>>,
    stopped: AtomicBool,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Notes the files for later.
pub(crate) fn write_list(modgraphics: &Path, files: &[LatestEntry]) -> std::io::Result<()> {
    let mut text = String::new();
    for file in files {
        let (archive, entry) = (&file.archive, file.entry_index);
        text.push_str(&format!("{archive}|{entry}|{}\n", file.path));
    }
    fs::write(modgraphics.join(LIST), text)
}

fn read_list(modgraphics: &Path) -> Option<Vec<GameFile>> {
    let text = fs::read_to_string(modgraphics.join(LIST)).ok()?;
    let file = |line: &str| {
        let mut parts = line.splitn(3, '|');
        let archive = parts.next()?.to_owned();
        let entry = parts.next()?.parse().ok()?;
        let path = parts.next()?.to_owned();
        SafeRelativePath::parse(&path).ok()?;
        let key = path.to_ascii_lowercase();
        Some(GameFile {
            archive,
            entry,
            path,
            key,
        })
    };
    let mut files: Vec<_> = text.lines().filter_map(file).collect();
    files.sort_by(|a, b| a.key.cmp(&b.key));
    Some(files)
}

/// From now on [`fetch`] finds what an earlier start has left. Without a list there is nothing to do.
pub(crate) fn open(home: &Path, game: &Path) {
    let store = Store::open(home.join("modgraphics"), game.join("maindata"));
    *lock(&STORE) = store.map(Arc::new);
}

/// Unpacks the rest in the background.
pub(crate) fn start() {
    let Some(store) = lock(&STORE).clone() else {
        return;
    };
    std::thread::spawn(move || {
        // Processor and disk are given to everything else first.
        unsafe { SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_BEGIN) };
        store.unpack_all();
    });
}

/// Ends the background work, so that the folder can be deleted.
pub(crate) fn stop() {
    let Some(store) = lock(&STORE).take() else {
        return;
    };
    store.stopped.store(true, Ordering::Relaxed);
    let mut states = lock(&store.states);
    while states.contains(&State::Busy) {
        states = (store.finished.wait(states)).unwrap_or_else(PoisonError::into_inner);
    }
}

/// Makes sure that a file, or everything in a folder, of `modgraphics` is unpacked.
pub(crate) fn fetch(path: &Path) {
    let store = lock(&STORE).clone();
    if let Some(store) = store {
        store.fetch(path);
    }
}

/// All models at once, on all processor cores.
#[cfg(test)]
pub(crate) fn unpack_everything(home: &Path, game: &Path) {
    let folder = home.join("modgraphics");
    let store = Store::open(folder.clone(), game.join("maindata")).unwrap();
    store.fetch(&folder.join("data"));
    store.unpack_all();
    assert!(!folder.join(LIST).exists());
}

impl Store {
    fn open(folder: PathBuf, maindata: PathBuf) -> Option<Self> {
        let files = read_list(&folder)?;
        Some(Self {
            states: Mutex::new(vec![State::Packed; files.len()]),
            folder,
            maindata,
            files,
            finished: Condvar::new(),
            archives: Mutex::default(),
            stopped: AtomicBool::new(false),
        })
    }

    fn fetch(&self, path: &Path) {
        let Ok(path) = path.strip_prefix(&self.folder) else {
            return;
        };
        let key = path.to_string_lossy().replace('\\', "/");
        let mut wanted: Vec<usize> = self.find(&key.to_ascii_lowercase()).collect();
        {
            let states = lock(&self.states);
            wanted.retain(|&index| states[index] != State::Done);
        }
        self.sort_by_archive(&mut wanted);
        let groups: Vec<_> = wanted.chunks(NEIGHBOURS).collect();
        match groups.as_slice() {
            [] => {}
            [group] => self.unpack(group),
            groups => drop(parallel(groups, |_| {}, |group| self.unpack(group))),
        }
    }

    /// The file `key`, or the files in the folder `key`.
    fn find(&self, key: &str) -> Range<usize> {
        let at = self.files.partition_point(|file| file.key.as_str() < key);
        if self.files.get(at).is_some_and(|file| file.key == key) {
            return at..at + 1;
        }
        let folder = format!("{}/", key.trim_end_matches('/'));
        let start = (self.files).partition_point(|file| file.key < folder);
        let count = (self.files[start..]).partition_point(|file| file.key.starts_with(&folder));
        start..start + count
    }

    fn sort_by_archive(&self, files: &mut [usize]) {
        files.sort_by_key(|&index| (&self.files[index].archive, self.files[index].entry));
    }

    fn unpack_all(&self) {
        let mut files: Vec<usize> = (0..self.files.len()).collect();
        self.sort_by_archive(&mut files);
        for group in files.chunks(NEIGHBOURS) {
            if self.stopped.load(Ordering::Relaxed) {
                return;
            }
            self.unpack(group);
        }
        // A file that could not be written is tried again at the next start.
        if !lock(&self.states).contains(&State::Packed) {
            let _ = fs::remove_file(self.folder.join(LIST));
            let mut current = lock(&STORE);
            if (current.as_ref()).is_some_and(|store| std::ptr::eq(Arc::as_ptr(store), self)) {
                *current = None;
            }
        }
    }

    /// Unpacks files that stand next to each other in the archives.
    fn unpack(&self, group: &[usize]) {
        let archives: Vec<_> = group
            .chunk_by(|&a, &b| self.files[a].archive == self.files[b].archive)
            .collect();
        for files in archives {
            let name = &self.files[files[0]].archive;
            let archive = self.archive(name);
            let mut reader = (archive.as_ref())
                .map_err(Clone::clone)
                .and_then(|archive| archive.reader().map_err(|error| error.to_string()));
            for &index in files {
                if !self.begin(index) {
                    continue;
                }
                let state = match &mut reader {
                    Ok(reader) => self.write(&self.files[index], reader),
                    Err(error) => Err(error.clone()),
                };
                lock(&self.states)[index] = state.unwrap_or_else(|error| {
                    eprintln!("warning: {}: {error}", self.files[index].path);
                    State::Packed
                });
                self.finished.notify_all();
            }
        }
    }

    fn write(&self, file: &GameFile, reader: &mut RdaReader) -> Result<State, String> {
        let target = self.folder.join(&file.path);
        // An earlier start has written it; a mod may have replaced it since.
        if target.is_file() {
            return Ok(State::Done);
        }
        let entries = reader.archive().entries();
        let same = |entry: usize| {
            entries
                .get(entry)
                .is_some_and(|there| there.path == file.path)
        };
        // An update of the game moves the entries.
        let entry = match same(file.entry) {
            true => Some(file.entry),
            false => (0..entries.len()).find(|&entry| same(entry)),
        };
        // The original leaves out a file that cannot be read, too.
        let bytes = match entry.map(|entry| reader.read_entry(entry)) {
            Some(Ok(bytes)) => bytes,
            Some(Err(error)) => {
                eprintln!("warning: {}: {error}", file.path);
                return Ok(State::Done);
            }
            None => return Ok(State::Done),
        };
        if let Some(folder) = target.parent() {
            fs::create_dir_all(folder).map_err(|error| error.to_string())?;
        }
        // A file that is there is complete, also when the program is ended here.
        let part = self.folder.join(format!("{}.part", file.path));
        (fs::write(&part, bytes).and_then(|()| fs::rename(&part, &target)))
            .map_err(|error| error.to_string())?;
        Ok(State::Done)
    }

    /// `false` for a file that is there; waits while another thread writes it.
    fn begin(&self, index: usize) -> bool {
        let mut states = lock(&self.states);
        while states[index] == State::Busy {
            states = (self.finished.wait(states)).unwrap_or_else(PoisonError::into_inner);
        }
        if states[index] == State::Done || self.stopped.load(Ordering::Relaxed) {
            return false;
        }
        states[index] = State::Busy;
        true
    }

    fn archive(&self, name: &str) -> Result<Arc<RdaArchive>, String> {
        if let Some(archive) = lock(&self.archives).get(name) {
            return Ok(archive.clone());
        }
        let archive = RdaArchive::open(self.maindata.join(name));
        let archive = Arc::new(archive.map_err(|error| error.to_string())?);
        let mut open = lock(&self.archives);
        // The tables are big; two archives in turn are enough.
        if open.len() > 1 {
            open.clear();
        }
        open.insert(name.to_owned(), archive.clone());
        Ok(archive)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store(folder: &Path, files: &[&str]) -> Store {
        let lines = files.iter().map(|path| format!("data0.rda|0|{path}\n"));
        fs::write(folder.join(LIST), lines.collect::<String>()).unwrap();
        Store::open(folder.to_owned(), folder.to_owned()).unwrap()
    }

    #[test]
    fn a_path_finds_its_file_or_everything_in_the_folder() {
        let dir = tempfile::tempdir().unwrap();
        let files = [
            "data/a/Mill/mill.cfg",
            "data/a/mill/maps/m_2.dds",
            "data/a/mill2/x.cfg",
        ];
        let store = store(dir.path(), &files);
        let find = |key| -> Vec<&str> {
            store
                .find(key)
                .map(|index| store.files[index].path.as_str())
                .collect()
        };
        assert_eq!(find("data/a/mill/mill.cfg"), [files[0]]);
        assert_eq!(find("data/a/mill"), [files[1], files[0]]);
        assert_eq!(find("data/a/mill2"), [files[2]]);
        assert!(find("data/a/mil").is_empty() && find("data/z").is_empty());
    }

    #[test]
    fn a_missing_archive_leaves_the_file_for_the_next_start() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("there.cfg"), "12").unwrap();
        let store = store(dir.path(), &["there.cfg", "gone.cfg"]);
        store.fetch(&dir.path().join("gone.cfg"));
        store.fetch(Path::new("C:/elsewhere/x.cfg"));
        store.unpack_all();
        assert!(lock(&store.states).contains(&State::Packed));
        assert!(dir.path().join(LIST).is_file());
    }
}
