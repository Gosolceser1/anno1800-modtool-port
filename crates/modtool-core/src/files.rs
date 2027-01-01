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
    Io(PathBuf, io::Error),
    /// An entry name is not valid UTF-8.
    InvalidName(String),
}

/// Read a directory as `(file name, path)` pairs in the order Windows keeps the
/// folder ([`windows_order_key`]).
pub fn sorted_entries(dir: &Path) -> Result<Vec<(String, PathBuf)>, SortedDirError> {
    let io = |source| SortedDirError::Io(dir.to_path_buf(), source);
    let mut entries: Vec<(String, PathBuf)> = fs::read_dir(dir)
        .map_err(io)?
        .map(|entry| {
            let entry = entry.map_err(io)?;
            let name = entry.file_name().into_string().map_err(|name| {
                SortedDirError::InvalidName(format!("{}/{}", dir.display(), name.to_string_lossy()))
            })?;
            Ok((name, entry.path()))
        })
        .collect::<Result<_, _>>()?;
    entries.sort_by_cached_key(|entry| windows_order_key(&entry.0));
    Ok(entries)
}

/// The order Windows keeps a folder in (NTFS): names compared in capitals, 16-bit unit by unit.
/// So `_x` comes after `Zebra`, and `[`, `]`, `^`, `_` lie between the capitals and the small
/// letters: sorting by the name in small letters gives another order for exactly these.
/// `FileFindFirstFile` and `_FileListToArray` of the original give files in this order, so
/// "the first file found" and the order of a list are decided by it.
pub fn windows_order_key(name: &str) -> Vec<u16> {
    let mut key = Vec::with_capacity(name.len());
    let mut units = [0u16; 2];
    for letter in name.chars() {
        // Windows' table maps one unit to one unit; a letter whose capital is longer (ß) stays.
        let mut capitals = letter.to_uppercase();
        let capital = match (capitals.next(), capitals.next()) {
            (Some(capital), None) if capital.len_utf16() == 1 && letter.len_utf16() == 1 => capital,
            _ => letter,
        };
        key.extend_from_slice(capital.encode_utf16(&mut units));
    }
    key
}

/// Sort file or folder names in the order Windows keeps a folder in.
pub fn sort_names_as_windows<T: AsRef<str>>(names: &mut [T]) {
    names.sort_by_cached_key(|name| windows_order_key(name.as_ref()));
}

/// Sort paths by their file name in the order Windows keeps a folder in.
pub fn sort_paths_as_windows(paths: &mut [PathBuf]) {
    paths.sort_by_cached_key(|path| {
        windows_order_key(&path.file_name().unwrap_or_default().to_string_lossy())
    });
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

    /// The order a real folder with these eight names came back in from `FileFindFirstFile`
    /// on NTFS, and the two shipped files of 131764.
    #[test]
    fn names_sort_as_windows_keeps_a_folder() {
        let mut names = ["k", "_u", "b9", "B1", "a", "1", "-m", "b10"];
        names.sort_by_cached_key(|name| windows_order_key(name));
        assert_eq!(names, ["-m", "1", "a", "B1", "b10", "b9", "k", "_u"]);
        let mut names = [
            "131764 [TradeContractFeature].xml",
            "131764 [TradeContractFeatureBonus].xml",
        ];
        names.sort_by_cached_key(|name| windows_order_key(name));
        assert!(names[0].contains("Bonus"), "B comes before ]");
        assert_eq!(windows_order_key("ä"), windows_order_key("Ä"));
        assert_eq!(
            windows_order_key("ß"),
            "ß".encode_utf16().collect::<Vec<_>>()
        );
    }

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
        for name in ["-m", "1", "a", "B1", "b10", "b9", "k", "_u"] {
            fs::write(folder.path().join(name), b"").unwrap();
        }
        let names: Vec<String> = sorted_entries(folder.path())
            .unwrap()
            .into_iter()
            .map(|(name, _)| name)
            .collect();
        assert_eq!(names, ["-m", "1", "a", "B1", "b10", "b9", "k", "_u"]);
    }

    #[test]
    fn the_sort_helpers_use_windows_folder_order() {
        let mut names = vec!["k", "_u", "b9", "B1", "a", "1", "-m", "b10"];
        sort_names_as_windows(&mut names);
        let expected = ["-m", "1", "a", "B1", "b10", "b9", "k", "_u"];
        assert_eq!(names, expected);
        let mut paths: Vec<PathBuf> = expected
            .iter()
            .rev()
            .map(|name| PathBuf::from("root").join(name))
            .collect();
        sort_paths_as_windows(&mut paths);
        let names: Vec<String> = paths
            .into_iter()
            .map(|path| path.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, expected);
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
