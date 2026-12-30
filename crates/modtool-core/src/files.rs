//! Writing files without leaving half of one behind, and walking and copying folders.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// Writes a file through a temporary neighbour, so a crash or a full disk leaves the old one.
pub fn atomic_write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let folder = path
        .parent()
        .filter(|folder| !folder.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(folder)?;
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let number = COUNTER.fetch_add(1, Ordering::Relaxed);
    let temporary = folder.join(format!(".{name}.{}.{number}.tmp", std::process::id()));
    let result = (|| {
        let mut file = fs::File::create(&temporary)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temporary, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
}

/// Error from [`sorted_entries`].
#[derive(Debug)]
pub enum SortedDirError {
    /// Reading the directory or one of its entries failed.
    Io { path: PathBuf, source: io::Error },
    /// An entry name is not valid UTF-8.
    InvalidName { path: String },
}

/// Read a directory as `(file name, path)` pairs sorted by name.
pub fn sorted_entries(dir: &Path) -> Result<Vec<(String, PathBuf)>, SortedDirError> {
    let mut entries = Vec::new();
    let read = fs::read_dir(dir).map_err(|source| SortedDirError::Io {
        path: dir.to_path_buf(),
        source,
    })?;
    for entry in read {
        let entry = entry.map_err(|source| SortedDirError::Io {
            path: dir.to_path_buf(),
            source,
        })?;
        let file_name = entry.file_name();
        let Some(name) = file_name.to_str() else {
            return Err(SortedDirError::InvalidName {
                path: format!("{}/{}", dir.display(), file_name.to_string_lossy()),
            });
        };
        entries.push((name.to_owned(), entry.path()));
    }
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(entries)
}

/// Whether an entry of a folder is a file, links followed like `Path::is_file`. Windows tells it
/// together with the folder's list; asking for each path again costs a second per 10,000 files.
pub fn is_file(entry: &fs::DirEntry) -> bool {
    entry
        .file_type()
        .is_ok_and(|kind| kind.is_file() || (kind.is_symlink() && entry.path().is_file()))
}

/// The same for folders, like `Path::is_dir`.
pub fn is_dir(entry: &fs::DirEntry) -> bool {
    entry
        .file_type()
        .is_ok_and(|kind| kind.is_dir() || (kind.is_symlink() && entry.path().is_dir()))
}

/// Copies a folder and replaces the files that `target` already has.
pub fn copy_tree(source: &Path, target: &Path) -> io::Result<()> {
    fs::create_dir_all(target)?;
    for entry in fs::read_dir(source)? {
        let entry = entry?;
        let destination = target.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_tree(&entry.path(), &destination)?;
        } else {
            fs::copy(entry.path(), destination)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_and_copies_leave_no_temporary_files() {
        let folder = tempfile::tempdir().unwrap();
        let from = folder.path().join("from");
        atomic_write(&from.join("a/b.txt"), b"one").unwrap();
        atomic_write(&from.join("a/b.txt"), b"two").unwrap();
        assert_eq!(fs::read(from.join("a/b.txt")).unwrap(), b"two");
        assert_eq!(fs::read_dir(from.join("a")).unwrap().count(), 1);
        let to = folder.path().join("to");
        copy_tree(&from, &to).unwrap();
        copy_tree(&from, &to).unwrap();
        assert_eq!(fs::read(to.join("a/b.txt")).unwrap(), b"two");
    }

    #[test]
    fn sorted_entries_reads_names_in_order() {
        let folder = tempfile::tempdir().unwrap();
        fs::write(folder.path().join("b"), b"").unwrap();
        fs::write(folder.path().join("a"), b"").unwrap();
        let names: Vec<String> = sorted_entries(folder.path())
            .unwrap()
            .into_iter()
            .map(|(name, _)| name)
            .collect();
        assert_eq!(names, ["a", "b"]);
    }

    #[test]
    fn entries_tell_files_from_folders() {
        let folder = tempfile::tempdir().unwrap();
        fs::create_dir(folder.path().join("sub")).unwrap();
        fs::write(folder.path().join("file"), b"").unwrap();
        for entry in fs::read_dir(folder.path()).unwrap().flatten() {
            assert_eq!(is_file(&entry), entry.path().is_file());
            assert_eq!(is_dir(&entry), entry.path().is_dir());
            assert_ne!(is_file(&entry), is_dir(&entry));
        }
    }
}
