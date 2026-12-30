//! Retail game-data resolution across the maindata archive stack.
//!
//! Anno 1800 boots `maindata/file.db`, which names 38 `.rda` archives in load
//! order: `data0.rda` … `data33.rda`, then `de_de0.rda`, `en_us0.rda`,
//! `fr_fr0.rda`, `ru_ru0.rda`. Later entries override earlier ones. The same
//! path can therefore exist in many archives with only the last copy live;
//! for example the current `assets.xml` is in `data33.rda` while `data0.rda`
//! carries a much older 90 MB snapshot.
//!
//! This module resolves winners by scanning the RDA directories in that same
//! order. It does not parse `maindata/file.db`; scanning the archive metadata
//! gives the same winner for every path that exists in an archive (the game's
//! index additionally holds memory-resident records and virtual `.a7m|member`
//! paths, neither of which is needed to select the boot XML documents).

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::rda::{RdaArchive, RdaError};

#[derive(Debug, Error)]
pub enum GameError {
    #[error("I/O error at {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("RDA error in {archive}: {source}")]
    Rda {
        archive: PathBuf,
        #[source]
        source: RdaError,
    },
}

/// One winning live entry after resolving archive precedence.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LatestEntry {
    /// Archive-relative path from the winning archive.
    pub path: String,
    /// File name of the winning archive (e.g. `data33.rda`).
    pub archive: String,
    /// Position of the archive in the game's load order (0 = data0.rda).
    pub archive_index: usize,
    /// Index of the entry within that archive's directory.
    pub entry_index: usize,
    pub size: u64,
    pub stored_size: u64,
    pub offset: u64,
    pub timestamp: u64,
    pub compressed: bool,
    pub encrypted: bool,
    pub memory_resident: bool,
}

/// Rank a retail archive file name in load order.
///
/// `data0.rda` … `data33.rda` come first, then the four language archives in
/// the order recovered for `maindata/file.db`: `de_de0`, `en_us0`, `fr_fr0`,
/// `ru_ru0`. Unknown names and `benchmark.rda` are not part of the normal
/// archive stack and return `None`.
pub fn archive_rank(file_name: &str) -> Option<(u8, u32)> {
    let lower = file_name.to_ascii_lowercase();
    if let Some(number) = lower
        .strip_prefix("data")
        .and_then(|rest| rest.strip_suffix(".rda"))
        .and_then(|digits| digits.parse::<u32>().ok())
    {
        return Some((0, number));
    }
    match lower.as_str() {
        "de_de0.rda" => Some((1, 0)),
        "en_us0.rda" => Some((1, 1)),
        "fr_fr0.rda" => Some((1, 2)),
        "ru_ru0.rda" => Some((1, 3)),
        _ => None,
    }
}

/// The retail archive stack under `maindata`, in ascending load order.
pub fn archive_load_order(maindata: &Path) -> Result<Vec<PathBuf>, GameError> {
    let entries = fs::read_dir(maindata).map_err(|source| GameError::Io {
        path: maindata.to_path_buf(),
        source,
    })?;
    let mut archives = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|source| GameError::Io {
            path: maindata.to_path_buf(),
            source,
        })?;
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        if let Some(rank) = archive_rank(name) {
            archives.push((rank, name.to_ascii_lowercase(), path));
        }
    }
    archives.sort_by(|left, right| left.0.cmp(&right.0).then_with(|| left.1.cmp(&right.1)));
    Ok(archives.into_iter().map(|(_, _, path)| path).collect())
}

/// Resolve the winning live entry for every archive path in the retail stack.
///
/// A deleted entry in a later archive removes the path (tombstone), matching
/// the game's `Flags & 8` handling. Paths are compared ASCII-case-insensitively
/// because the engine's path trie folds `A..Z`.
pub fn discover_latest(maindata: &Path) -> Result<Vec<LatestEntry>, GameError> {
    newest_entries(maindata, true)
}

/// Like [`discover_latest`], but a file that a later archive deletes stays in
/// its last version. RDAExtract.exe of ModTool works this way.
pub fn discover_newest_versions(maindata: &Path) -> Result<Vec<LatestEntry>, GameError> {
    newest_entries(maindata, false)
}

fn newest_entries(maindata: &Path, follow_deletions: bool) -> Result<Vec<LatestEntry>, GameError> {
    let archives = archive_load_order(maindata)?;
    let mut winners: BTreeMap<String, LatestEntry> = BTreeMap::new();
    for (archive_index, archive_path) in archives.iter().enumerate() {
        let archive = RdaArchive::open(archive_path).map_err(|source| GameError::Rda {
            archive: archive_path.clone(),
            source,
        })?;
        let archive_name = archive_path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or_default()
            .to_owned();
        for (entry_index, entry) in archive.entries().iter().enumerate() {
            if entry.path.is_empty() {
                continue;
            }
            let key = entry.path.to_ascii_lowercase();
            if entry.is_deleted() {
                if follow_deletions {
                    winners.remove(&key);
                }
                continue;
            }
            winners.insert(
                key,
                LatestEntry {
                    path: entry.path.clone(),
                    archive: archive_name.clone(),
                    archive_index,
                    entry_index,
                    size: entry.size,
                    stored_size: entry.stored_size,
                    offset: entry.offset,
                    timestamp: entry.timestamp,
                    compressed: entry.manifest_flags().compressed,
                    encrypted: entry.manifest_flags().encrypted,
                    memory_resident: entry.manifest_flags().memory_resident,
                },
            );
        }
    }
    Ok(winners.into_values().collect())
}

/// Read the winning bytes for one [`LatestEntry`].
///
/// The archive is opened for this call; callers extracting many entries from
/// the same archive should group them and reuse a reader instead.
pub fn read_latest(maindata: &Path, entry: &LatestEntry) -> Result<Vec<u8>, GameError> {
    let archive_path = maindata.join(&entry.archive);
    let archive = RdaArchive::open(&archive_path).map_err(|source| GameError::Rda {
        archive: archive_path,
        source,
    })?;
    archive
        .read_entry(entry.entry_index)
        .map_err(|source| GameError::Rda {
            archive: maindata.join(&entry.archive),
            source,
        })
}
