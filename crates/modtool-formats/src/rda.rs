//! RDA (`Resource File V2.2`) reader used by Anno 1800.
//!
//! The implementation follows the behavior recovered from ModTool's
//! `ModTool.dll` and from the files of the game. It is defensive: offsets and sizes are
//! checked before allocation, block chains must advance and terminate at EOF,
//! decompression is capped, and entries are never path-joined here.
//!
//! Supported paths:
//! - v2.2 (validated on bundled `.a7t` fixtures and retail `data*.rda`);
//! - the v2.0 branch present in the old reader (code-derived, no fixture);
//! - zlib-compressed and LCG-obfuscated blocks (legacy code-derived paths);
//! - plain blocks and memory-resident/packed "one piece" blocks.
//!
//! Nested RDA archives are represented as their member bytes; automatic
//! recursive expansion is outside this layer.

// Keep to the declared MSRV; `slice::as_chunks` is newer than Rust 1.88.
#![allow(clippy::chunks_exact_to_as_chunks)]

use std::cell::RefCell;
use std::collections::HashSet;
use std::fmt;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use flate2::read::ZlibDecoder;
use modtool_core::EntryFlags;
use thiserror::Error;

pub const RDA_MAGIC_V22: &[u8] = b"Resource File V2.2";
pub const RDA_HEADER_SIZE: usize = 0x318;
const FIRST_BLOCK_POINTER_OFFSET: usize = 0x310;
const BLOCK_HEADER_SIZE: usize = 0x20;
const ENTRY_SIZE: usize = 0x230;
const ENTRY_NAME_SIZE: usize = 0x208;
const MEMORY_SIZES_SIZE: u64 = 0x10;

pub const FLAG_COMPRESSED: u32 = 1;
pub const FLAG_ENCRYPTED: u32 = 2;
pub const FLAG_MEMORY_RESIDENT: u32 = 4;
pub const FLAG_DELETED: u32 = 8;

const DEFAULT_MAX_DIRECTORY_BYTES: u64 = 512 * 1024 * 1024;
const DEFAULT_MAX_ENTRY_BYTES: u64 = 1024 * 1024 * 1024;
const DEFAULT_MAX_BLOCKS: usize = 1_000_000;
const DEFAULT_MAX_ENTRIES: usize = 4_000_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RdaVersion {
    V2_0,
    V2_2,
}

impl RdaVersion {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::V2_0 => "2.0",
            Self::V2_2 => "2.2",
        }
    }

    /// LCG seed from the recovered ModTool `BinaryExtension.GetDecryptionSeed`.
    fn decryption_seed(self) -> u32 {
        match self {
            Self::V2_0 => 666_666,
            Self::V2_2 => 1_908_874_353, // 0x71C71C71
        }
    }
}

impl fmt::Display for RdaVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, Copy)]
pub struct RdaLimits {
    pub max_directory_bytes: u64,
    pub max_entry_bytes: u64,
    pub max_blocks: usize,
    pub max_entries: usize,
}

impl Default for RdaLimits {
    fn default() -> Self {
        Self {
            max_directory_bytes: DEFAULT_MAX_DIRECTORY_BYTES,
            max_entry_bytes: DEFAULT_MAX_ENTRY_BYTES,
            max_blocks: DEFAULT_MAX_BLOCKS,
            max_entries: DEFAULT_MAX_ENTRIES,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RdaPiece {
    /// File offset of the stored (possibly compressed) one-piece payload.
    pub offset: u64,
    pub stored_size: u64,
    /// Size after block-level decompression. Individual entries are slices.
    pub size: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RdaBlock {
    pub index: usize,
    /// File offset of the 32-byte block header.
    pub offset: u64,
    pub flags: u32,
    pub file_count: u32,
    pub directory_stored_size: u64,
    pub directory_size: u64,
    pub next_block: u64,
    pub piece: Option<RdaPiece>,
}

impl RdaBlock {
    pub fn is_compressed(&self) -> bool {
        self.flags & FLAG_COMPRESSED != 0
    }

    pub fn is_encrypted(&self) -> bool {
        self.flags & FLAG_ENCRYPTED != 0
    }

    pub fn is_memory_resident(&self) -> bool {
        self.flags & FLAG_MEMORY_RESIDENT != 0
    }

    pub fn is_deleted(&self) -> bool {
        self.flags & FLAG_DELETED != 0
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RdaEntry {
    pub block_index: usize,
    /// UTF-16LE name from the fixed 520-byte field (NUL-terminated).
    pub path: String,
    /// For one-piece blocks this is relative to the unpacked piece; otherwise
    /// it is an absolute archive offset (memory-resident blocks that are not
    /// packed are normalized to absolute offsets while reading metadata).
    pub offset: u64,
    pub stored_size: u64,
    pub size: u64,
    /// Raw modification-time field, commonly Unix seconds; 0 means unknown.
    pub timestamp: u64,
    pub unknown: u64,
    /// Effective block flags for this entry.
    pub flags: u32,
}

impl RdaEntry {
    pub fn manifest_flags(&self) -> EntryFlags {
        EntryFlags {
            compressed: self.flags & FLAG_COMPRESSED != 0,
            encrypted: self.flags & FLAG_ENCRYPTED != 0,
            memory_resident: self.flags & FLAG_MEMORY_RESIDENT != 0,
            deleted: self.flags & FLAG_DELETED != 0,
        }
    }

    pub fn is_deleted(&self) -> bool {
        self.flags & FLAG_DELETED != 0
    }
}

#[derive(Debug, Error)]
pub enum RdaError {
    #[error("I/O error: {0}")]
    Io(#[from] io::Error),
    #[error("not an RDA archive: {0}")]
    NotRda(String),
    #[error("unsupported RDA header version: first bytes {0:02x?}")]
    UnsupportedVersion([u8; 2]),
    #[error("archive is too short: {actual} bytes (v2.2 header needs at least {RDA_HEADER_SIZE})")]
    TooShort { actual: u64 },
    #[error("first block pointer {pointer:#x} is outside the archive (size {file_size:#x})")]
    BadFirstBlock { pointer: u64, file_size: u64 },
    #[error("block at {offset:#x} is truncated: {context}")]
    Truncated { offset: u64, context: &'static str },
    #[error("block chain cycle or non-advancing next pointer at {offset:#x}")]
    BadNextBlock { offset: u64 },
    #[error("block at {offset:#x} uses unsupported flags {flags:#x}")]
    UnsupportedBlockFlags { offset: u64, flags: u32 },
    #[error("block at {offset:#x} has {count} entries but directory uncompressed size {size} != {} ", u64::from(*count) * ENTRY_SIZE as u64)]
    DirectorySizeMismatch { offset: u64, count: u32, size: u64 },
    #[error("limit exceeded: {what} ({value} > {limit})")]
    LimitExceeded {
        what: &'static str,
        value: u64,
        limit: u64,
    },
    #[error("block at {offset:#x} needs {count} entries, beyond the archive entry limit")]
    TooManyEntries { offset: u64, count: u64 },
    #[error("invalid UTF-16LE archive name in entry {entry}")]
    InvalidEntryName { entry: usize },
    #[error("entry index {0} is out of range ({1} entries)")]
    EntryIndexOutOfRange(usize, usize),
    #[error("entry {0:?} is a deleted tombstone and has no extractable payload")]
    DeletedEntry(String),
    #[error("entry data for {path:?} is truncated or outside its block payload")]
    EntryRange { path: String },
    #[error("decompression failed for {context}: {source}")]
    Decompress {
        context: &'static str,
        #[source]
        source: io::Error,
    },
    #[error("size mismatch for {context}: expected {expected} bytes, got {actual}")]
    DecompressedSizeMismatch {
        context: &'static str,
        expected: u64,
        actual: u64,
    },
    #[error("entry {path:?} cannot be read as stored: {reason}")]
    EntryRead { path: String, reason: String },
    #[error("unsupported memory-resident representation for block {block}: {reason}")]
    UnsupportedMemoryBlock { block: usize, reason: &'static str },
    #[error(
        "encrypted RDA blocks are legacy-only; this archive uses it on block {block} and is rejected until a fixture exists"
    )]
    // Kept separate from UnsupportedBlockFlags so callers can tell why.
    EncryptedFixtureRequired { block: usize },
}

pub struct RdaArchive {
    path: PathBuf,
    version: RdaVersion,
    file_size: u64,
    first_block: u64,
    blocks: Vec<RdaBlock>,
    entries: Vec<RdaEntry>,
    limits: RdaLimits,
}

impl RdaArchive {
    pub fn open(path: impl AsRef<Path>) -> Result<Self, RdaError> {
        Self::open_with_limits(path, RdaLimits::default())
    }

    pub fn open_with_limits(path: impl AsRef<Path>, limits: RdaLimits) -> Result<Self, RdaError> {
        let path = path.as_ref().to_path_buf();
        let mut file = File::open(&path)?;
        let file_size = file.metadata()?.len();
        if file_size < RDA_HEADER_SIZE as u64 {
            return Err(RdaError::TooShort { actual: file_size });
        }

        let mut header = [0u8; RDA_HEADER_SIZE];
        file.seek(SeekFrom::Start(0))?;
        file.read_exact(&mut header)?;
        let first_two = [header[0], header[1]];
        let version = match first_two {
            [b'R', 0] => RdaVersion::V2_0,
            [b'R', b'e'] => {
                if &header[..RDA_MAGIC_V22.len()] != RDA_MAGIC_V22 {
                    return Err(RdaError::NotRda(format!(
                        "expected {:?}, got {:?}",
                        String::from_utf8_lossy(RDA_MAGIC_V22),
                        String::from_utf8_lossy(&header[..RDA_MAGIC_V22.len()])
                    )));
                }
                RdaVersion::V2_2
            }
            other => return Err(RdaError::UnsupportedVersion(other)),
        };
        let first_block = u64::from_le_bytes(
            header[FIRST_BLOCK_POINTER_OFFSET..FIRST_BLOCK_POINTER_OFFSET + 8]
                .try_into()
                .expect("fixed 8-byte slice"),
        );
        if first_block != file_size
            && (first_block < RDA_HEADER_SIZE as u64 || first_block > file_size)
        {
            return Err(RdaError::BadFirstBlock {
                pointer: first_block,
                file_size,
            });
        }

        let mut blocks = Vec::new();
        let mut entries = Vec::new();
        let mut seen = HashSet::new();
        let mut offset = first_block;
        while offset < file_size {
            if !seen.insert(offset) {
                return Err(RdaError::BadNextBlock { offset });
            }
            if blocks.len() >= limits.max_blocks {
                return Err(RdaError::LimitExceeded {
                    what: "RDA blocks",
                    value: blocks.len() as u64 + 1,
                    limit: limits.max_blocks as u64,
                });
            }

            let header = read_at(
                &mut file,
                offset,
                BLOCK_HEADER_SIZE,
                file_size,
                "block header",
            )?;
            let flags = le_u32(&header, 0);
            let file_count = le_u32(&header, 4);
            let directory_stored_size = le_u64(&header, 8);
            let directory_size = le_u64(&header, 16);
            let next_block = le_u64(&header, 24);

            if flags & !0x0f != 0 {
                return Err(RdaError::UnsupportedBlockFlags { offset, flags });
            }
            if next_block <= offset || next_block > file_size {
                return Err(RdaError::BadNextBlock { offset });
            }
            let expected_directory = u64::from(file_count).checked_mul(ENTRY_SIZE as u64).ok_or(
                RdaError::DirectorySizeMismatch {
                    offset,
                    count: file_count,
                    size: directory_size,
                },
            )?;
            if expected_directory != directory_size {
                return Err(RdaError::DirectorySizeMismatch {
                    offset,
                    count: file_count,
                    size: directory_size,
                });
            }
            if directory_size > limits.max_directory_bytes
                || directory_stored_size > limits.max_directory_bytes
            {
                return Err(RdaError::LimitExceeded {
                    what: "RDA directory bytes",
                    value: directory_size.max(directory_stored_size),
                    limit: limits.max_directory_bytes,
                });
            }
            let entry_total = entries.len() as u64 + u64::from(file_count);
            if entry_total > limits.max_entries as u64 {
                return Err(RdaError::TooManyEntries {
                    offset,
                    count: entry_total,
                });
            }

            let block_index = blocks.len();
            let mut piece = None;

            if file_count != 0 {
                let memory = flags & FLAG_MEMORY_RESIDENT != 0;
                let directory_end = if memory {
                    offset
                        .checked_sub(MEMORY_SIZES_SIZE)
                        .ok_or(RdaError::Truncated {
                            offset,
                            context: "memory-resident size record",
                        })?
                } else {
                    offset
                };
                let directory_start = directory_end.checked_sub(directory_stored_size).ok_or(
                    RdaError::Truncated {
                        offset,
                        context: "directory stored bytes",
                    },
                )?;
                let directory_stored_data = read_at(
                    &mut file,
                    directory_start,
                    usize_from_u64(
                        directory_stored_size,
                        "RDA directory storage",
                        limits.max_directory_bytes,
                    )?,
                    file_size,
                    "directory payload",
                )?;
                let mut directory_bytes = directory_stored_data;
                if flags & FLAG_ENCRYPTED != 0 {
                    decrypt_lcg(&mut directory_bytes, version.decryption_seed());
                }
                let directory_bytes = if flags & FLAG_COMPRESSED != 0 {
                    inflate_exact(
                        &directory_bytes,
                        directory_size,
                        limits.max_directory_bytes,
                        "RDA directory",
                    )?
                } else {
                    if directory_bytes.len() as u64 != directory_size {
                        return Err(RdaError::DecompressedSizeMismatch {
                            context: "RDA directory",
                            expected: directory_size,
                            actual: directory_bytes.len() as u64,
                        });
                    }
                    directory_bytes
                };

                // For memory-resident blocks the list and the optional one-piece
                // blob are preceded by two u64s (stored size, unpacked size).
                // The format notes in the supplied Anno reference docs confirm
                // this layout for both packed and plain pieces.
                let mut base_offset = 0u64;
                if memory {
                    let sizes = read_at(
                        &mut file,
                        offset - MEMORY_SIZES_SIZE,
                        MEMORY_SIZES_SIZE as usize,
                        file_size,
                        "memory-resident size record",
                    )?;
                    let blob_stored = le_u64(&sizes, 0);
                    let blob_size = le_u64(&sizes, 8);
                    if blob_size > limits.max_entry_bytes {
                        return Err(RdaError::LimitExceeded {
                            what: "RDA memory-resident piece bytes",
                            value: blob_size,
                            limit: limits.max_entry_bytes,
                        });
                    }
                    let blob_start =
                        directory_start
                            .checked_sub(blob_stored)
                            .ok_or(RdaError::Truncated {
                                offset,
                                context: "memory-resident piece",
                            })?;
                    if blob_stored > 0 {
                        ensure_range(blob_start, blob_stored, file_size, "memory-resident piece")?;
                    }
                    if flags & FLAG_COMPRESSED != 0 {
                        piece = Some(RdaPiece {
                            offset: blob_start,
                            stored_size: blob_stored,
                            size: blob_size,
                        });
                    } else {
                        // Plain (unpacked) memory-resident entries carry absolute
                        // offsets into the blob; normalize them to archive offsets.
                        base_offset = blob_start;
                    }
                }

                for (local_entry, chunk) in directory_bytes.chunks_exact(ENTRY_SIZE).enumerate() {
                    let raw_name = &chunk[..ENTRY_NAME_SIZE];
                    let units: Vec<u16> = raw_name
                        .chunks_exact(2)
                        .map(|two| u16::from_le_bytes([two[0], two[1]]))
                        .take_while(|&unit| unit != 0)
                        .collect();
                    let path = String::from_utf16(&units)
                        .map_err(|_| RdaError::InvalidEntryName { entry: local_entry })?;
                    let relative = le_u64(chunk, ENTRY_NAME_SIZE);
                    let entry_offset = if piece.is_some() {
                        relative
                    } else {
                        base_offset
                            .checked_add(relative)
                            .ok_or(RdaError::EntryRange { path: path.clone() })?
                    };
                    entries.push(RdaEntry {
                        block_index,
                        path,
                        offset: entry_offset,
                        stored_size: le_u64(chunk, ENTRY_NAME_SIZE + 8),
                        size: le_u64(chunk, ENTRY_NAME_SIZE + 16),
                        timestamp: le_u64(chunk, ENTRY_NAME_SIZE + 24),
                        unknown: le_u64(chunk, ENTRY_NAME_SIZE + 32),
                        flags,
                    });
                }
            }

            blocks.push(RdaBlock {
                index: block_index,
                offset,
                flags,
                file_count,
                directory_stored_size,
                directory_size,
                next_block,
                piece,
            });
            offset = next_block;
        }

        if offset != file_size {
            return Err(RdaError::BadNextBlock { offset });
        }

        Ok(Self {
            path,
            version,
            file_size,
            first_block,
            blocks,
            entries,
            limits,
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn version(&self) -> RdaVersion {
        self.version
    }

    pub fn file_size(&self) -> u64 {
        self.file_size
    }

    pub fn first_block(&self) -> u64 {
        self.first_block
    }

    pub fn blocks(&self) -> &[RdaBlock] {
        &self.blocks
    }

    pub fn entries(&self) -> &[RdaEntry] {
        &self.entries
    }

    pub fn limits(&self) -> RdaLimits {
        self.limits
    }

    pub fn live_entry_count(&self) -> usize {
        self.entries
            .iter()
            .filter(|entry| !entry.is_deleted())
            .count()
    }

    /// Open a reader that caches the most recently unpacked one-piece block.
    /// Reuse one reader for sequential extraction from the same archive.
    pub fn reader(&self) -> Result<RdaReader<'_>, RdaError> {
        Ok(RdaReader {
            archive: self,
            file: File::open(&self.path)?,
            piece_cache: RefCell::new(None),
        })
    }

    /// Convenience for reading a single entry; opens a fresh file handle.
    pub fn read_entry(&self, index: usize) -> Result<Vec<u8>, RdaError> {
        self.reader()?.read_entry(index)
    }
}

pub struct RdaReader<'a> {
    archive: &'a RdaArchive,
    file: File,
    piece_cache: RefCell<Option<(usize, Vec<u8>)>>,
}

impl<'a> RdaReader<'a> {
    pub fn archive(&self) -> &'a RdaArchive {
        self.archive
    }

    /// Read and decode one entry into a new buffer.
    pub fn read_entry(&mut self, index: usize) -> Result<Vec<u8>, RdaError> {
        let archive = self.archive;
        let entry = archive
            .entries
            .get(index)
            .ok_or(RdaError::EntryIndexOutOfRange(index, archive.entries.len()))?;
        if entry.is_deleted() {
            return Err(RdaError::DeletedEntry(entry.path.clone()));
        }
        let block = &archive.blocks[entry.block_index];
        if let Some(piece) = &block.piece {
            self.ensure_piece(block, piece)?;
            let cache = self.piece_cache.borrow();
            let (_, whole) = cache.as_ref().expect("piece cache was just populated");
            let start = usize_from_u64(entry.offset, "entry offset", piece.size)?;
            let len = usize_from_u64(entry.size, "entry size", piece.size)?;
            let end = start.checked_add(len).ok_or_else(|| RdaError::EntryRange {
                path: entry.path.clone(),
            })?;
            let slice = whole.get(start..end).ok_or_else(|| RdaError::EntryRange {
                path: entry.path.clone(),
            })?;
            return Ok(slice.to_vec());
        }

        if block.is_memory_resident() && block.is_encrypted() {
            return Err(RdaError::UnsupportedMemoryBlock {
                block: block.index,
                reason: "encrypted memory-resident block without a packed piece is not supported",
            });
        }

        let stored_len = usize_from_u64(
            entry.stored_size,
            "entry stored size",
            archive.limits.max_entry_bytes,
        )?;
        ensure_range(
            entry.offset,
            entry.stored_size,
            archive.file_size,
            "entry data",
        )?;
        let raw = read_at(
            &mut self.file,
            entry.offset,
            stored_len,
            archive.file_size,
            "entry data",
        )?;
        let mut bytes = raw;
        if block.is_encrypted() {
            decrypt_lcg(&mut bytes, archive.version.decryption_seed());
        }
        if block.is_compressed() {
            inflate_exact(
                &bytes,
                entry.size,
                archive.limits.max_entry_bytes,
                "RDA entry",
            )
        } else {
            if bytes.len() as u64 != entry.size {
                return Err(RdaError::EntryRead {
                    path: entry.path.clone(),
                    reason: format!(
                        "stored {} bytes for declared uncompressed size {} (block not compressed)",
                        bytes.len(),
                        entry.size
                    ),
                });
            }
            Ok(bytes)
        }
    }

    fn ensure_piece(&mut self, block: &RdaBlock, piece: &RdaPiece) -> Result<(), RdaError> {
        if self
            .piece_cache
            .borrow()
            .as_ref()
            .is_some_and(|(cached, _)| *cached == block.index)
        {
            return Ok(());
        }
        let stored_len = usize_from_u64(
            piece.stored_size,
            "piece stored size",
            self.archive.limits.max_entry_bytes,
        )?;
        ensure_range(
            piece.offset,
            piece.stored_size,
            self.archive.file_size,
            "piece",
        )?;
        let mut raw = read_at(
            &mut self.file,
            piece.offset,
            stored_len,
            self.archive.file_size,
            "piece",
        )?;
        if block.is_encrypted() {
            decrypt_lcg(&mut raw, self.archive.version.decryption_seed());
        }
        let whole = if block.is_compressed() {
            inflate_exact(
                &raw,
                piece.size,
                self.archive.limits.max_entry_bytes,
                "RDA piece",
            )?
        } else {
            if raw.len() as u64 != piece.size {
                return Err(RdaError::DecompressedSizeMismatch {
                    context: "RDA piece",
                    expected: piece.size,
                    actual: raw.len() as u64,
                });
            }
            raw
        };
        *self.piece_cache.borrow_mut() = Some((block.index, whole));
        Ok(())
    }
}

fn le_u32(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().expect("4-byte slice"))
}

fn le_u64(bytes: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(bytes[at..at + 8].try_into().expect("8-byte slice"))
}

fn usize_from_u64(value: u64, what: &'static str, limit: u64) -> Result<usize, RdaError> {
    if value > limit {
        return Err(RdaError::LimitExceeded { what, value, limit });
    }
    usize::try_from(value).map_err(|_| RdaError::LimitExceeded {
        what,
        value,
        limit: usize::MAX as u64,
    })
}

fn ensure_range(
    offset: u64,
    length: u64,
    file_size: u64,
    context: &'static str,
) -> Result<(), RdaError> {
    let end = offset
        .checked_add(length)
        .ok_or(RdaError::Truncated { offset, context })?;
    if end > file_size {
        return Err(RdaError::Truncated { offset, context });
    }
    Ok(())
}

fn read_at(
    file: &mut File,
    offset: u64,
    length: usize,
    file_size: u64,
    context: &'static str,
) -> Result<Vec<u8>, RdaError> {
    ensure_range(offset, length as u64, file_size, context)?;
    let mut bytes = vec![0u8; length];
    file.seek(SeekFrom::Start(offset))?;
    file.read_exact(&mut bytes)?;
    Ok(bytes)
}

fn inflate_exact(
    input: &[u8],
    expected: u64,
    limit: u64,
    context: &'static str,
) -> Result<Vec<u8>, RdaError> {
    if expected > limit {
        return Err(RdaError::LimitExceeded {
            what: context,
            value: expected,
            limit,
        });
    }
    let expected_usize = usize::try_from(expected).map_err(|_| RdaError::LimitExceeded {
        what: context,
        value: expected,
        limit: usize::MAX as u64,
    })?;
    let decoder = ZlibDecoder::new(input);
    let mut limited = decoder.take(expected.saturating_add(1));
    let mut out = Vec::with_capacity(expected_usize.min(1024 * 1024));
    limited
        .read_to_end(&mut out)
        .map_err(|source| RdaError::Decompress { context, source })?;
    if out.len() as u64 != expected {
        return Err(RdaError::DecompressedSizeMismatch {
            context,
            expected,
            actual: out.len() as u64,
        });
    }
    Ok(out)
}

/// Recovered ModTool XOR stream. It is symmetric: applying it again restores
/// the input (with an odd final byte left unchanged).
pub fn decrypt_lcg(bytes: &mut [u8], seed: u32) {
    let mut state = seed;
    let pairs = bytes.len() / 2;
    for i in 0..pairs {
        state = state.wrapping_mul(214_013).wrapping_add(2_531_011);
        let key = ((state >> 16) & 0x7fff) as u16;
        let at = i * 2;
        let word = u16::from_le_bytes([bytes[at], bytes[at + 1]]) ^ key;
        let encoded = word.to_le_bytes();
        bytes[at] = encoded[0];
        bytes[at + 1] = encoded[1];
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::Compression;
    use flate2::write::ZlibEncoder;
    use std::io::Write;
    use tempfile::tempdir;

    fn zlib(bytes: &[u8]) -> Vec<u8> {
        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::fast());
        encoder.write_all(bytes).unwrap();
        encoder.finish().unwrap()
    }

    fn entry_record(name: &str, offset: u64, stored: u64, size: u64, time: u64) -> Vec<u8> {
        let mut entry = vec![0u8; ENTRY_SIZE];
        for (slot, unit) in entry[..ENTRY_NAME_SIZE]
            .chunks_exact_mut(2)
            .zip(name.encode_utf16())
        {
            slot.copy_from_slice(&unit.to_le_bytes());
        }
        entry[ENTRY_NAME_SIZE..ENTRY_NAME_SIZE + 8].copy_from_slice(&offset.to_le_bytes());
        entry[ENTRY_NAME_SIZE + 8..ENTRY_NAME_SIZE + 16].copy_from_slice(&stored.to_le_bytes());
        entry[ENTRY_NAME_SIZE + 16..ENTRY_NAME_SIZE + 24].copy_from_slice(&size.to_le_bytes());
        entry[ENTRY_NAME_SIZE + 24..ENTRY_NAME_SIZE + 32].copy_from_slice(&time.to_le_bytes());
        entry
    }

    /// Build a v2.2 archive with one block and one entry.
    /// Layout: header | data | [directory] | [16-byte memory sizes] | block header.
    fn archive_with(flags: u32, payload: &[u8], name: &str) -> Vec<u8> {
        let encoded_payload = if flags & FLAG_COMPRESSED != 0 {
            zlib(payload)
        } else {
            payload.to_vec()
        };
        let memory = flags & FLAG_MEMORY_RESIDENT != 0;
        let mut file = vec![0u8; RDA_HEADER_SIZE];
        file[..RDA_MAGIC_V22.len()].copy_from_slice(RDA_MAGIC_V22);
        let data_offset = file.len() as u64;
        if flags & FLAG_ENCRYPTED != 0 {
            let mut encrypted = encoded_payload.clone();
            decrypt_lcg(&mut encrypted, RdaVersion::V2_2.decryption_seed());
            file.extend_from_slice(&encrypted);
        } else {
            file.extend_from_slice(&encoded_payload);
        }

        let (entry_offset, entry_stored, entry_size) = if memory {
            (0u64, payload.len() as u64, payload.len() as u64)
        } else {
            (
                data_offset,
                encoded_payload.len() as u64,
                payload.len() as u64,
            )
        };
        let directory = entry_record(name, entry_offset, entry_stored, entry_size, 1234);
        let directory_payload = if flags & FLAG_COMPRESSED != 0 {
            zlib(&directory)
        } else {
            directory
        };
        let directory_stored_size = directory_payload.len() as u64;
        if flags & FLAG_ENCRYPTED != 0 {
            let mut encrypted = directory_payload;
            decrypt_lcg(&mut encrypted, RdaVersion::V2_2.decryption_seed());
            file.extend_from_slice(&encrypted);
        } else {
            file.extend_from_slice(&directory_payload);
        }
        if memory {
            file.extend_from_slice(&(encoded_payload.len() as u64).to_le_bytes());
            file.extend_from_slice(&(payload.len() as u64).to_le_bytes());
        }
        let block_offset = file.len() as u64;
        file.extend_from_slice(&flags.to_le_bytes());
        file.extend_from_slice(&1u32.to_le_bytes());
        file.extend_from_slice(&directory_stored_size.to_le_bytes());
        file.extend_from_slice(&(ENTRY_SIZE as u64).to_le_bytes());
        file.extend_from_slice(&(block_offset + BLOCK_HEADER_SIZE as u64).to_le_bytes());
        file[FIRST_BLOCK_POINTER_OFFSET..FIRST_BLOCK_POINTER_OFFSET + 8]
            .copy_from_slice(&block_offset.to_le_bytes());
        file
    }

    fn open_bytes(bytes: Vec<u8>) -> (tempfile::TempDir, RdaArchive) {
        let dir = tempdir().unwrap();
        let path = dir.path().join("fixture.rda");
        std::fs::write(&path, bytes).unwrap();
        let archive = RdaArchive::open(&path).unwrap();
        (dir, archive)
    }

    #[test]
    fn lcg_vector_matches_the_recovered_algorithm() {
        let mut data = [0x34, 0x12, 0x78, 0x56, 0x9a];
        let mut expected = data;
        expected.copy_from_slice(&[0x86, 0x71, 0x89, 0x4f, 0x9a]);
        decrypt_lcg(&mut data, 1_908_874_353);
        assert_eq!(data, expected);
        decrypt_lcg(&mut data, 1_908_874_353);
        assert_eq!(data, [0x34, 0x12, 0x78, 0x56, 0x9a]);
    }

    #[test]
    fn reads_plain_compressed_and_obfuscated_entries() {
        let payload = b"hello RDA fixture\nsecond line\n";
        for flags in [
            0,
            FLAG_COMPRESSED,
            FLAG_ENCRYPTED,
            FLAG_COMPRESSED | FLAG_ENCRYPTED,
        ] {
            let (_dir, archive) = open_bytes(archive_with(flags, payload, "data/hello.txt"));
            assert_eq!(archive.version(), RdaVersion::V2_2);
            assert_eq!(archive.blocks().len(), 1);
            assert_eq!(archive.entries().len(), 1);
            let entry = &archive.entries()[0];
            assert_eq!(entry.path, "data/hello.txt");
            assert_eq!(entry.size, payload.len() as u64);
            assert_eq!(archive.read_entry(0).unwrap(), payload);
        }
    }

    #[test]
    fn reads_packed_memory_resident_piece() {
        let payload = b"one packed piece with two entries 0123456789";
        let (_dir, archive) = open_bytes(archive_with(
            FLAG_COMPRESSED | FLAG_MEMORY_RESIDENT,
            payload,
            "gamedata.data",
        ));
        assert_eq!(
            archive.blocks()[0].piece.as_ref().unwrap().size,
            payload.len() as u64
        );
        assert_eq!(archive.read_entry(0).unwrap(), payload);
    }

    #[test]
    fn rejects_pathological_links_and_bad_sizes() {
        let mut bytes = archive_with(FLAG_COMPRESSED, b"abcdef", "a.txt");
        let block_offset = le_u64(&bytes, FIRST_BLOCK_POINTER_OFFSET);
        let at = block_offset as usize + 24;
        bytes[at..at + 8].copy_from_slice(&0u64.to_le_bytes());
        let dir = tempdir().unwrap();
        let path = dir.path().join("bad.rda");
        std::fs::write(&path, bytes).unwrap();
        assert!(matches!(
            RdaArchive::open(&path),
            Err(RdaError::BadNextBlock { .. })
        ));

        let too_short = vec![0u8; 20];
        std::fs::write(&path, too_short).unwrap();
        assert!(matches!(
            RdaArchive::open(&path),
            Err(RdaError::TooShort { .. })
        ));
    }

    #[test]
    fn limits_reject_an_oversized_declared_directory() {
        let (_dir, archive) = open_bytes(archive_with(0, b"x", "a.txt"));
        // Reading the same archive with a zero directory cap must fail before
        // allocating a directory buffer.
        let path = archive.path().to_path_buf();
        let result = RdaArchive::open_with_limits(
            path,
            RdaLimits {
                max_directory_bytes: 1,
                ..RdaLimits::default()
            },
        );
        assert!(matches!(result, Err(RdaError::LimitExceeded { .. })));
    }
}
