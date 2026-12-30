//! Small filesystem helpers shared by the compiler writer and the mod store.
//!
//! All deletions in this crate go through these helpers and only ever target
//! directories/files that this crate created or moved itself. Symbolic links
//! and Windows reparse points are never followed or deleted through.

use std::ffi::OsString;
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use sha2::{Digest, Sha256};

static NEXT_ID: AtomicU64 = AtomicU64::new(0);

/// `true` for symbolic links and (on Windows) any reparse point, including
/// junctions. Such entries are rejected in mod sources and as install targets.
pub(crate) fn is_link_or_reparse(metadata: &fs::Metadata) -> bool {
    if metadata.file_type().is_symlink() {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
        if metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return true;
        }
    }
    false
}

/// `symlink_metadata` with `NotFound` mapped to `None`.
pub(crate) fn symlink_metadata_opt(path: &Path) -> io::Result<Option<fs::Metadata>> {
    match fs::symlink_metadata(path) {
        Ok(metadata) => Ok(Some(metadata)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

/// Remove a file or directory tree that this crate owns. Missing paths are
/// treated as success. Links are removed as links, never traversed.
pub(crate) fn remove_path(path: &Path) -> io::Result<()> {
    match symlink_metadata_opt(path)? {
        None => Ok(()),
        Some(metadata) => {
            if metadata.file_type().is_dir() && !is_link_or_reparse(&metadata) {
                fs::remove_dir_all(path)
            } else if cfg!(windows) && metadata.file_type().is_symlink() {
                // Directory symlinks/junctions are removed with remove_dir on
                // Windows; removing the link never touches its target.
                match fs::remove_dir(path) {
                    Ok(()) => Ok(()),
                    Err(_) => fs::remove_file(path),
                }
            } else {
                fs::remove_file(path)
            }
        }
    }
}

/// SHA-256 of a byte slice, lowercase hex.
pub(crate) fn sha256_bytes(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hex_digest(&hasher.finalize())
}

/// SHA-256 and size of a file, lowercase hex.
pub(crate) fn sha256_file(path: &Path) -> io::Result<(u64, String)> {
    let mut file = fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 64 * 1024];
    let mut total = 0u64;
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        total += read as u64;
        hasher.update(&buffer[..read]);
    }
    Ok((total, hex_digest(&hasher.finalize())))
}

fn hex_digest(digest: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(digest.len() * 2);
    for &byte in digest {
        out.push(HEX[(byte >> 4) as usize] as char);
        out.push(HEX[(byte & 0x0f) as usize] as char);
    }
    out
}

/// A fresh, unguessable-enough child name under `parent`. The path is not
/// created. Used for rename destinations (backup stashes, rollback bins).
pub(crate) fn unique_child_path(parent: &Path, prefix: &str) -> PathBuf {
    for _ in 0..10_000 {
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let candidate = parent.join(format!("{prefix}-{}-{id}", std::process::id()));
        match symlink_metadata_opt(&candidate) {
            Ok(None) => return candidate,
            Ok(Some(_)) => continue,
            Err(_) => return candidate,
        }
    }
    parent.join(format!("{prefix}-{}-fallback", std::process::id()))
}

/// An exclusively created temporary directory that is removed on drop unless
/// disarmed after being renamed into place.
#[derive(Debug)]
pub(crate) struct TempDirGuard {
    path: PathBuf,
    armed: bool,
}

impl TempDirGuard {
    pub(crate) fn create(parent: &Path, prefix: &str) -> io::Result<Self> {
        for _ in 0..10_000 {
            let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
            let candidate = parent.join(format!("{prefix}-{}-{id}", std::process::id()));
            match fs::create_dir(&candidate) {
                Ok(()) => {
                    return Ok(Self {
                        path: candidate,
                        armed: true,
                    });
                }
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(error),
            }
        }
        Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            format!(
                "could not create a unique staging directory under {}",
                parent.display()
            ),
        ))
    }

    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    /// Give up ownership: the directory now lives on under its new name.
    pub(crate) fn disarm(&mut self) -> PathBuf {
        self.armed = false;
        self.path.clone()
    }
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        if self.armed {
            let _ = remove_path(&self.path);
        }
    }
}

/// Resolve a path to an absolute, lexically normalized path without following
/// symlinks and without adding a Windows `\\?\` verbatim prefix in the common
/// case. Falls back to the input when the platform call fails.
pub(crate) fn absolute_path(path: &Path) -> PathBuf {
    match std::path::absolute(path) {
        Ok(absolute) => absolute,
        Err(_) => path.to_path_buf(),
    }
}

/// Canonicalize an existing path, or canonicalize the longest existing
/// ancestor and append the remaining components. Used only for overlap and
/// root-identity checks, never for paths shown to callers.
pub(crate) fn best_effort_canonical(path: &Path) -> PathBuf {
    let absolute = absolute_path(path);
    let mut existing: &Path = &absolute;
    let mut suffix: Vec<OsString> = Vec::new();
    loop {
        if let Ok(canonical) = fs::canonicalize(existing) {
            let mut result = canonical;
            for component in suffix.iter().rev() {
                result.push(component);
            }
            return result;
        }
        match (existing.parent(), existing.file_name()) {
            (Some(parent), Some(name)) => {
                suffix.push(name.to_os_string());
                existing = parent;
            }
            _ => return absolute,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn digest_matches_known_vectors() {
        assert_eq!(
            sha256_bytes(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_bytes(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}
