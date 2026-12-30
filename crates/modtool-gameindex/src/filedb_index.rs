//! Streaming reader for the Anno 1800 `maindata/file.db` archive index
//! (FileDB v3), the VFS resolution built on it, and the byte reader for
//! entries it points at.
//!
//! # Confirmed file layout (installed 5.5 build)
//!
//! `maindata/file.db` is 589,185,296 bytes and a FileDB **v3** document. Its
//! node stream starts at offset 0 and ends at the tag dictionary; the last 24
//! bytes are the footer:
//!
//! ```text
//! -24  u32  reserved (0)
//! -20  u32  node count including the implicit root (6,650,774)
//! -16  u32  tag dictionary offset (589,185,016)
//! -12  u32  attribute dictionary offset (589,185,104)
//!  -8  u32  8 (meaning not decoded in the reference; kept verbatim)
//!  -4  i32  v3 sentinel 0xFFFFFFFD (-3)
//! ```
//!
//! Every chunk is `u32 payload_size, u32 id`, followed by `payload_size`
//! bytes of payload padded to an 8-byte boundary (`(size + 7) & !7`). Tags
//! and END chunks carry no payload; `id == 0` closes one level, `id == 1` is
//! the implicit `None` container and `id >= 0x8000` is an attribute.
//!
//! The 1800 document is a real tree (117's `file_h.db` is flat):
//!
//! ```text
//! ArchiveMap
//!   FileTree
//!     PathMap
//!       (KEY dir-name, None { PathMap*, FileMap* })*
//!     FileMap
//!       (KEY file-name, None { attributes })*
//!   FileTree END
//!   ArchiveFiles
//!     (None { KEY "maindata/<archive>.rda", KEY 0x00 })*
//!   ArchiveFiles END
//!   LastArchiveFile (UTF-16LE attribute)
//!   ResidentBuffers
//!     (None { Size u32, Buffer bytes })*
//!   ResidentBuffers END
//! ArchiveMap END
//! (root END)
//! ```
//!
//! The 1800 `0x8000` key is the **UTF-16 file or directory name**; unlike
//! 117's flat FileMap there is no FNV-1a64 hash. Attribute IDs are resolved
//! **by name** from the attribute dictionary because the IDs are not in name
//! order (`Flags` is 0x8003 while `UncompressedSize` is 0x8006).
//!
//! # Confirmed content (installed 5.5 build)
//!
//! * 442,067 live records + 606,849 tombstones (`Flags & 8`) = 1,048,916
//!   `FileName` records; 0 duplicate paths.
//! * Flags: 0 on 436,094 live records, 1 (compressed) on 695, 4 (resident)
//!   on 5,278, 8 (deleted) on 606,849. No `Flags & 2` (encrypted) records.
//! * 38 archives in `ArchiveFiles` order `data0..data33`, `de_de0`, `en_us0`,
//!   `fr_fr0`, `ru_ru0`; `LastArchiveFile = maindata/ru_ru0.rda`.
//! * 4 resident buffers holding 5,278 records (2,910 `.ifo`, 1,866 `.cfg`,
//!   497 `.fc`, 5 `.bfg`).
//! * 695 compressed `.a7m|gamedata.data` / `.a7t|gamedata.data` /
//!   `|rd3d.data` member records. Their `Position` is an absolute offset in
//!   the outer archive, already at the zlib stream (`78 01`); the
//!   `.a7m`/`.a7t` container itself is a separate stored record.
//! * 32 live records have no position and zero sizes (e.g. some Python/Lua
//!   stub files); strict VFS lookup (`CompressedSize != 0 && UncompressedSize
//!   != 0`) rejects them. 5,384 live records omit `ArchiveFileIndex` and
//!   therefore belong to archive 0 (`data0.rda`).
//! * MD5 of the file is `4e72cc883480ea26b719089537dd6981`.
//!
//! `modtool_formats::filedb::FileDbDocument` would materialise all 6.65M
//! nodes (and copies every name and payload); the reference reader avoids a
//! DOM and the `maindata/file.db` parser here streams chunks from a
//! `BufReader`, keeping only the 1,048,916 records that callers need. The
//! formats crate is still reused for `detect_version`, the RDA flag
//! constants, the recovered XOR stream and the archive load order.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{BufReader, Cursor, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use flate2::read::ZlibDecoder;
use globset::GlobBuilder;
use modtool_formats::filedb::{FileDbVersion, detect_version};
use modtool_formats::game::{GameError, archive_load_order};
use modtool_formats::rda::{
    FLAG_COMPRESSED, FLAG_DELETED, FLAG_ENCRYPTED, FLAG_MEMORY_RESIDENT, decrypt_lcg,
};
use serde::Serialize;
use thiserror::Error;

/// MD5 of the installed 5.5 `maindata/file.db`.
pub const REFERENCE_MD5: &str = "4e72cc883480ea26b719089537dd6981";
/// Reference counts for the installed 5.5 `maindata/file.db`.
pub const REFERENCE_LIVE_RECORDS: usize = 442_067;
pub const REFERENCE_TOMBSTONES: usize = 606_849;
pub const REFERENCE_RESIDENT_RECORDS: usize = 5_278;
pub const REFERENCE_RESIDENT_BUFFERS: usize = 4;
pub const REFERENCE_ARCHIVES: usize = 38;
pub const REFERENCE_COMPRESSED_RECORDS: usize = 695;
pub const REFERENCE_STORED_RECORDS: usize = 441_372;
pub const REFERENCE_LAST_ARCHIVE_FILE: &str = "maindata/ru_ru0.rda";
/// The archive names in `ArchiveFiles` order, as confirmed by the reference.
pub const REFERENCE_ARCHIVE_ORDER: [&str; 38] = [
    "data0.rda",
    "data1.rda",
    "data2.rda",
    "data3.rda",
    "data4.rda",
    "data5.rda",
    "data6.rda",
    "data7.rda",
    "data8.rda",
    "data9.rda",
    "data10.rda",
    "data11.rda",
    "data12.rda",
    "data13.rda",
    "data14.rda",
    "data15.rda",
    "data16.rda",
    "data17.rda",
    "data18.rda",
    "data19.rda",
    "data20.rda",
    "data21.rda",
    "data22.rda",
    "data23.rda",
    "data24.rda",
    "data25.rda",
    "data26.rda",
    "data27.rda",
    "data28.rda",
    "data29.rda",
    "data30.rda",
    "data31.rda",
    "data32.rda",
    "data33.rda",
    "de_de0.rda",
    "en_us0.rda",
    "fr_fr0.rda",
    "ru_ru0.rda",
];

/// The implicit `None` tag id used by file.db (never in a dictionary).
const NONE_TAG_ID: u16 = 1;
/// The implicit node-key attribute id (never in a dictionary).
const KEY_ATTRIBUTE_ID: u16 = 0x8000;
/// XOR stream seed recovered for `Flags & 2` (no shipped 1800 record uses it).
const XOR_SEED: u32 = 0x71c7_1c71;
/// Upper bound for dictionaries and attribute payloads, to fail cleanly on
/// garbage instead of trying to allocate absurd sizes.
const MAX_DICTIONARY_ENTRIES: u32 = 65_536;
const MAX_ATTRIBUTE_BYTES: u64 = 16 << 20;

/// Attribute-presence bits stored in [`FileEntry::attribute_mask`].
pub mod attr_mask {
    pub const FILE_NAME: u16 = 1 << 0;
    pub const ARCHIVE_FILE_INDEX: u16 = 1 << 1;
    pub const MODIFICATION_TIME: u16 = 1 << 2;
    pub const FLAGS: u16 = 1 << 3;
    pub const POSITION: u16 = 1 << 4;
    pub const UNCOMPRESSED_SIZE: u16 = 1 << 5;
    pub const RESIDENT_BUFFER_INDEX: u16 = 1 << 6;
    pub const COMPRESSED_SIZE: u16 = 1 << 7;
}

#[derive(Debug, Error)]
pub enum IndexError {
    #[error("I/O error at {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("not a valid FileDB v3 archive index: {0}")]
    Malformed(String),
    #[error("unexpected chunk at byte {offset}: {what}")]
    UnexpectedChunk { offset: u64, what: String },
    #[error("archive error: {0}")]
    Archive(String),
    #[error("invalid glob pattern {pattern:?}: {message}")]
    Glob { pattern: String, message: String },
    #[error("entry has no archive location (zero size or no position): {path}")]
    NoLocation { path: String },
    #[error("entry is deleted (tombstone): {path}")]
    Deleted { path: String },
    #[error("entry read failed for {path}: {reason}")]
    Read { path: String, reason: String },
    #[error("the index was parsed from memory and has no source path to read from")]
    NoSourcePath,
    #[error("archive order error: {0}")]
    ArchiveOrder(String),
    #[error("truncated FileDB at byte {offset} while reading {what}")]
    Truncated { offset: u64, what: String },
}

impl IndexError {
    fn malformed(message: impl Into<String>) -> Self {
        Self::Malformed(message.into())
    }

    fn unexpected(offset: u64, what: impl Into<String>) -> Self {
        Self::UnexpectedChunk {
            offset,
            what: what.into(),
        }
    }

    fn io(path: &Path, source: std::io::Error) -> Self {
        Self::Io {
            path: path.to_path_buf(),
            source,
        }
    }
}

/// The 24-byte FileDB v3 footer, keeping every field verbatim.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct FileDbFooter {
    /// First footer word. Zero in both 1800 and 117; never read by the engine's
    /// footer parser.
    pub reserved: u32,
    /// Nodes including the implicit root (walked nodes + 1).
    pub node_count: u32,
    /// Offset of the tag dictionary (also the end of the node stream).
    pub tag_table_offset: u32,
    /// Offset of the attribute dictionary.
    pub attribute_table_offset: u32,
    /// `8` in both shipped builds; meaning not decoded in the reference.
    pub eight: u32,
    /// `-3` (`0xFFFFFFFD`) for v3.
    pub sentinel: i32,
}

/// One entry of `ArchiveFiles`, in load order (index = position).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ArchiveFile {
    /// Path as stored in `ArchiveFiles`, e.g. `maindata/data0.rda`.
    pub path: String,
    /// File name only, e.g. `data0.rda` (resolved against the `maindata` dir).
    pub file_name: String,
    /// The second `0x8000` key of the entry. One byte, `0x00` in all 38
    /// entries. Meaning not established in the reference.
    pub marker: Vec<u8>,
}

/// One entry of `ResidentBuffers`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ResidentBuffer {
    pub size: u32,
    /// Offset of the `Buffer` payload in `file.db` (not in an `.rda`).
    pub file_offset: u64,
}

/// One record of the `FileMap`, including tombstones.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FileEntry {
    /// Full path from the `FileName` attribute.
    pub path: String,
    /// Archive index; 0 when the attribute is absent (engine omission rule).
    pub archive_index: u32,
    /// Offset in the archive (absolute; for `.a7m|member` records this already
    /// points at the zlib stream in the outer archive).
    pub position: u64,
    /// Stored size: equal to `uncompressed_size` for stored/resident entries,
    /// and the zlib stream length for compressed entries.
    pub compressed_size: u64,
    /// Size after reading / inflating.
    pub uncompressed_size: u64,
    /// Unix seconds (u64, high word 0 in every shipped record).
    pub modification_time: u64,
    /// `1` compressed, `2` encrypted/XOR, `4` memory resident, `8` deleted.
    pub flags: u32,
    /// Index into `ResidentBuffers` when the attribute is present.
    pub resident_buffer_index: Option<u32>,
    /// Which attributes were present in the record (see [`attr_mask`]).
    pub attribute_mask: u16,
}

impl FileEntry {
    pub fn is_deleted(&self) -> bool {
        self.flags & FLAG_DELETED != 0
    }

    pub fn is_compressed(&self) -> bool {
        self.flags & FLAG_COMPRESSED != 0
    }

    pub fn is_encrypted(&self) -> bool {
        self.flags & FLAG_ENCRYPTED != 0
    }

    pub fn is_resident(&self) -> bool {
        self.flags & FLAG_MEMORY_RESIDENT != 0
    }

    /// The engine's strict VFS lookup (`FUN_140080f30`) requires a non-deleted
    /// record with non-zero compressed and uncompressed sizes. Resident
    /// records pass because they carry sizes; 32 location-less records do not.
    pub fn has_openable_location(&self) -> bool {
        !self.is_deleted() && self.compressed_size != 0 && self.uncompressed_size != 0
    }

    /// Whether this record names a member inside a container (contains `|`).
    pub fn is_virtual(&self) -> bool {
        self.path.contains('|')
    }

    /// `Some((container, member))` for `.a7m|member`-style paths.
    pub fn split_virtual(&self) -> Option<(&str, &str)> {
        self.path.split_once('|')
    }

    /// End of the stored byte span in the archive (or resident buffer).
    pub fn stored_end(&self) -> u64 {
        self.position.saturating_add(self.compressed_size)
    }

    /// Resident buffer index with the engine's omission rule applied: an
    /// absent `ResidentBufferIndex` attribute means buffer 0 (1,866 shipped
    /// `.cfg` records).
    pub fn resident_buffer_index_effective(&self) -> u32 {
        self.resident_buffer_index.unwrap_or(0)
    }
}

/// Result of a VFS path lookup.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VfsStatus<'a> {
    /// A live record.
    Live(&'a FileEntry),
    /// A tombstone: the path was removed from the VFS.
    Deleted(&'a FileEntry),
    /// No record at all.
    Absent,
}

/// Aggregate counts collected by the parser.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct IndexStats {
    pub file_size: u64,
    pub footer: FileDbFooter,
    /// Nodes walked (tags + attributes), excluding the implicit root.
    pub walked_nodes: u64,
    /// All chunks including END chunks and the final root END.
    pub chunks: u64,
    pub directories: usize,
    pub records: usize,
    pub live_records: usize,
    pub tombstones: usize,
    pub resident_records: usize,
    pub compressed_records: usize,
    pub stored_records: usize,
    pub virtual_records: usize,
    pub records_without_archive_index: usize,
    pub records_without_position: usize,
    pub records_without_sizes: usize,
    pub total_uncompressed_live: u64,
    pub archives: usize,
    pub resident_buffers: usize,
    pub resident_buffer_bytes: u64,
    pub duplicate_paths: usize,
    pub records_per_archive: Vec<usize>,
    pub tag_counts: BTreeMap<String, u64>,
    pub attribute_counts: BTreeMap<String, u64>,
}

/// One named reference check for the installed 5.5 build.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ReferenceCheck {
    pub name: &'static str,
    pub expected: String,
    pub actual: String,
    pub passed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ReferenceValidation {
    pub checks: Vec<ReferenceCheck>,
    pub passed: bool,
}

/// Parsed `maindata/file.db` index.
#[derive(Debug, Clone)]
pub struct FileDbIndex {
    footer: FileDbFooter,
    archives: Vec<ArchiveFile>,
    last_archive_file: String,
    resident_buffers: Vec<ResidentBuffer>,
    records: Vec<FileEntry>,
    /// Record indices sorted by ASCII-lowercased path (ties by file order).
    path_order: Vec<u32>,
    stats: IndexStats,
    source_path: Option<PathBuf>,
    /// Resident buffer payloads kept in memory only when the index was parsed
    /// from a byte slice (tests/fixtures); file-backed indexes seek instead.
    resident_payloads: Vec<Option<Vec<u8>>>,
}

impl FileDbIndex {
    /// Open and parse a `maindata/file.db`, streaming the node stream from
    /// disk. Only the records and their paths are kept in memory.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, IndexError> {
        let path = path.as_ref();
        let file = File::open(path).map_err(|source| IndexError::io(path, source))?;
        let file_size = file
            .metadata()
            .map_err(|source| IndexError::io(path, source))?
            .len();
        let mut reader = BufReader::with_capacity(1 << 20, file);
        let mut index = parse_stream(&mut reader, file_size, path)?;
        index.source_path = Some(path.to_path_buf());
        Ok(index)
    }

    /// Parse an in-memory file.db (tests and fixtures). Resident buffer
    /// payloads are copied into the index so [`Self::read_entry`] works
    /// without a file.
    pub fn parse(data: &[u8]) -> Result<Self, IndexError> {
        let mut cursor = Cursor::new(data);
        let mut index = parse_stream(&mut cursor, data.len() as u64, Path::new("<memory>"))?;
        index.resident_payloads = index
            .resident_buffers
            .iter()
            .map(|buffer| {
                let start = buffer.file_offset as usize;
                let end = start.saturating_add(buffer.size as usize);
                data.get(start..end).map(|bytes| bytes.to_vec())
            })
            .collect();
        Ok(index)
    }

    pub fn footer(&self) -> FileDbFooter {
        self.footer
    }

    /// The 38 archives in `ArchiveFiles` record order (index = load order).
    pub fn archives(&self) -> &[ArchiveFile] {
        &self.archives
    }

    pub fn last_archive_file(&self) -> &str {
        &self.last_archive_file
    }

    pub fn resident_buffers(&self) -> &[ResidentBuffer] {
        &self.resident_buffers
    }

    /// All records (live and tombstones) in document tree order.
    pub fn records(&self) -> &[FileEntry] {
        &self.records
    }

    pub fn stats(&self) -> &IndexStats {
        &self.stats
    }

    pub fn source_path(&self) -> Option<&Path> {
        self.source_path.as_deref()
    }

    /// All records in tree/directory order. Within each directory entries are
    /// sorted by name; the global order is depth-first, not a global path sort.
    pub fn entries(&self) -> impl Iterator<Item = &FileEntry> {
        self.records.iter()
    }

    pub fn live_entries(&self) -> impl Iterator<Item = &FileEntry> {
        self.records.iter().filter(|entry| !entry.is_deleted())
    }

    pub fn deleted_entries(&self) -> impl Iterator<Item = &FileEntry> {
        self.records.iter().filter(|entry| entry.is_deleted())
    }

    pub fn archive(&self, index: usize) -> Option<&ArchiveFile> {
        self.archives.get(index)
    }

    /// Archive file name (e.g. `data33.rda`) for a record's `archive_index`.
    pub fn archive_name(&self, entry: &FileEntry) -> Option<&str> {
        self.archives
            .get(entry.archive_index as usize)
            .map(|archive| archive.file_name.as_str())
    }

    /// Live resident records in tree order (`Flags & 4`).
    pub fn resident_entries(&self) -> impl Iterator<Item = &FileEntry> {
        self.live_entries().filter(|entry| entry.is_resident())
    }

    /// Live virtual `.a7m|member` / `.a7t|member` records in sorted path
    /// order. Virtual member paths are ordinary index records; this is a
    /// convenience view of the 695 shipped members.
    pub fn virtual_entries(&self) -> Vec<&FileEntry> {
        self.path_order
            .iter()
            .map(|&index| &self.records[index as usize])
            .filter(|entry| !entry.is_deleted() && entry.is_virtual())
            .collect()
    }

    /// Resolve a VFS path (ASCII case-insensitive, `\` accepted as `/`).
    ///
    /// Virtual `.a7m|member` paths are ordinary records: pass the full
    /// `container|member` string. A record with `Flags & 8` resolves as
    /// [`VfsStatus::Deleted`], matching `VFS_Exists` / the strict lookup.
    pub fn resolve(&self, path: &str) -> VfsStatus<'_> {
        let key = normalize_query(path);
        let Some(index) = self.find_last(&key) else {
            return VfsStatus::Absent;
        };
        let entry = &self.records[index];
        if entry.is_deleted() {
            VfsStatus::Deleted(entry)
        } else {
            VfsStatus::Live(entry)
        }
    }

    /// Any record (including a tombstone), case-insensitively.
    pub fn resolve_entry(&self, path: &str) -> Option<&FileEntry> {
        self.find_last(&normalize_query(path))
            .map(|index| &self.records[index])
    }

    /// Live record only (a tombstone resolves as absent here).
    pub fn resolve_live(&self, path: &str) -> Option<&FileEntry> {
        match self.resolve(path) {
            VfsStatus::Live(entry) => Some(entry),
            VfsStatus::Deleted(_) | VfsStatus::Absent => None,
        }
    }

    /// Strict engine lookup: live, non-deleted and with non-zero sizes.
    pub fn resolve_open(&self, path: &str) -> Option<&FileEntry> {
        self.resolve_live(path)
            .filter(|entry| entry.has_openable_location())
    }

    /// Resolve a virtual member path `container|member`.
    pub fn resolve_virtual(&self, container: &str, member: &str) -> VfsStatus<'_> {
        let path = format!(
            "{}|{}",
            container.trim_end_matches('|'),
            member.trim_start_matches('|')
        );
        self.resolve(&path)
    }

    /// Live entries whose normalized path starts with `prefix`
    /// (ASCII case-insensitive, `\` accepted as `/`).
    pub fn live_entries_with_prefix(&self, prefix: &str) -> Vec<&FileEntry> {
        self.entries_with_prefix_filtered(prefix, true)
    }

    /// All entries (including tombstones) under `prefix`.
    pub fn entries_with_prefix(&self, prefix: &str) -> Vec<&FileEntry> {
        self.entries_with_prefix_filtered(prefix, false)
    }

    fn entries_with_prefix_filtered(&self, prefix: &str, live_only: bool) -> Vec<&FileEntry> {
        let prefix = normalize_query(prefix);
        let mut out = Vec::new();
        let mut index = self.lower_bound(&prefix);
        while index < self.path_order.len() {
            let entry = &self.records[self.path_order[index] as usize];
            if !starts_with_ascii_lower(&entry.path, &prefix) {
                break;
            }
            if !live_only || !entry.is_deleted() {
                out.push(entry);
            }
            index += 1;
        }
        out
    }

    /// Live entries matching a glob (ASCII case-insensitive, `*` does not
    /// cross `/`, `**` does; `\` in the pattern is a path separator).
    pub fn glob_live(&self, pattern: &str) -> Result<Vec<&FileEntry>, IndexError> {
        let matcher = GlobBuilder::new(&pattern.replace('\\', "/"))
            .case_insensitive(true)
            .literal_separator(true)
            .build()
            .map_err(|error| IndexError::Glob {
                pattern: pattern.to_owned(),
                message: error.to_string(),
            })?
            .compile_matcher();
        Ok(self
            .records
            .iter()
            .filter(|entry| !entry.is_deleted() && matcher.is_match(entry.path.replace('\\', "/")))
            .collect())
    }

    /// Read the bytes of one live entry.
    ///
    /// * stored records: `uncompressed_size` bytes at `position` in the
    ///   archive named by `archive_index`;
    /// * compressed records (`Flags & 1`, the 695 `.a7m|member` entries):
    ///   `compressed_size` bytes at `position`, inflated as a zlib stream
    ///   with the engine's mandatory `78 01` header;
    /// * resident records (`Flags & 4`): `uncompressed_size` bytes at
    ///   `position` inside resident buffer `resident_buffer_index`;
    /// * `Flags & 2` records are XORed with the recovered LCG stream after
    ///   read/inflate (no 1800 record uses it; order inferred for compressed
    ///   records).
    ///
    /// `maindata_dir` is the directory holding `data0.rda` … `ru_ru0.rda`.
    pub fn read_entry(
        &self,
        maindata_dir: &Path,
        entry: &FileEntry,
    ) -> Result<Vec<u8>, IndexError> {
        if entry.is_deleted() {
            return Err(IndexError::Deleted {
                path: entry.path.clone(),
            });
        }
        if entry.compressed_size == 0 || entry.uncompressed_size == 0 {
            return Err(IndexError::NoLocation {
                path: entry.path.clone(),
            });
        }
        let expected = entry.uncompressed_size as usize;
        let mut bytes = if entry.is_resident() {
            self.read_resident(entry)?
        } else {
            self.read_archive_span(maindata_dir, entry)?
        };
        if entry.is_encrypted() {
            decrypt_lcg(&mut bytes, XOR_SEED);
        }
        if bytes.len() != expected {
            return Err(IndexError::Read {
                path: entry.path.clone(),
                reason: format!(
                    "read {} bytes, expected uncompressed size {}",
                    bytes.len(),
                    expected
                ),
            });
        }
        Ok(bytes)
    }

    /// Read a path from the VFS. Returns `Ok(None)` for absent, tombstoned or
    /// location-less paths (the strict engine lookup semantics).
    pub fn read_path(
        &self,
        maindata_dir: &Path,
        path: &str,
    ) -> Result<Option<Vec<u8>>, IndexError> {
        let Some(entry) = self.resolve_open(path) else {
            return Ok(None);
        };
        self.read_entry(maindata_dir, entry).map(Some)
    }

    fn read_resident(&self, entry: &FileEntry) -> Result<Vec<u8>, IndexError> {
        // `ResidentBufferIndex` is omitted when it is 0, like
        // `ArchiveFileIndex`: 1,866 of the 5,278 resident records (the `.cfg`
        // family in buffer 0) carry no attribute.
        let buffer_index = entry.resident_buffer_index_effective() as usize;
        let buffer = self
            .resident_buffers
            .get(buffer_index)
            .ok_or_else(|| IndexError::Read {
                path: entry.path.clone(),
                reason: format!(
                    "ResidentBufferIndex {buffer_index} is outside {} buffers",
                    self.resident_buffers.len()
                ),
            })?;
        let start = entry.position;
        let end = start.saturating_add(entry.uncompressed_size);
        if end > buffer.size as u64 {
            return Err(IndexError::Read {
                path: entry.path.clone(),
                reason: format!(
                    "resident range {start}..{end} exceeds buffer {buffer_index} size {}",
                    buffer.size
                ),
            });
        }
        if let Some(Some(payload)) = self.resident_payloads.get(buffer_index) {
            return Ok(payload[start as usize..end as usize].to_vec());
        }
        let source = self.source_path.as_ref().ok_or(IndexError::NoSourcePath)?;
        let mut file = File::open(source).map_err(|error| IndexError::io(source, error))?;
        file.seek(SeekFrom::Start(buffer.file_offset + start))
            .map_err(|error| IndexError::io(source, error))?;
        let mut out = vec![0u8; entry.uncompressed_size as usize];
        file.read_exact(&mut out)
            .map_err(|error| IndexError::io(source, error))?;
        Ok(out)
    }

    fn read_archive_span(
        &self,
        maindata_dir: &Path,
        entry: &FileEntry,
    ) -> Result<Vec<u8>, IndexError> {
        let archive = self
            .archives
            .get(entry.archive_index as usize)
            .ok_or_else(|| IndexError::Read {
                path: entry.path.clone(),
                reason: format!("archive index {} is out of range", entry.archive_index),
            })?;
        let archive_path = maindata_dir.join(&archive.file_name);
        let mut file =
            File::open(&archive_path).map_err(|error| IndexError::io(&archive_path, error))?;
        file.seek(SeekFrom::Start(entry.position))
            .map_err(|error| IndexError::io(&archive_path, error))?;
        if entry.is_compressed() {
            let mut stream = vec![0u8; entry.compressed_size as usize];
            file.read_exact(&mut stream)
                .map_err(|error| IndexError::io(&archive_path, error))?;
            if stream.len() < 2 || stream[0] != 0x78 || stream[1] != 0x01 {
                return Err(IndexError::Archive(format!(
                    "{}: compressed entry at {} has no 78 01 zlib header",
                    entry.path, entry.position
                )));
            }
            let mut decoder = ZlibDecoder::new(&stream[..]);
            let mut out = Vec::with_capacity(entry.uncompressed_size as usize);
            decoder
                .read_to_end(&mut out)
                .map_err(|error| IndexError::Read {
                    path: entry.path.clone(),
                    reason: format!("zlib inflate failed: {error}"),
                })?;
            if out.len() as u64 != entry.uncompressed_size {
                return Err(IndexError::Read {
                    path: entry.path.clone(),
                    reason: format!(
                        "inflated {} bytes, expected uncompressed size {}",
                        out.len(),
                        entry.uncompressed_size
                    ),
                });
            }
            Ok(out)
        } else {
            if entry.compressed_size != entry.uncompressed_size {
                return Err(IndexError::Read {
                    path: entry.path.clone(),
                    reason: format!(
                        "stored entry has compressed size {} != uncompressed size {}",
                        entry.compressed_size, entry.uncompressed_size
                    ),
                });
            }
            let mut out = vec![0u8; entry.uncompressed_size as usize];
            file.read_exact(&mut out)
                .map_err(|error| IndexError::io(&archive_path, error))?;
            Ok(out)
        }
    }

    /// MD5 of the source file (file-backed indexes only).
    pub fn md5(&self) -> Result<String, IndexError> {
        let source = self.source_path.as_ref().ok_or(IndexError::NoSourcePath)?;
        crate::checksum::md5_file(source).map_err(|error| IndexError::io(source, error))
    }

    /// Whether the MD5 of the source file equals [`REFERENCE_MD5`].
    pub fn verify_reference_md5(&self) -> Result<bool, IndexError> {
        Ok(self.md5()? == REFERENCE_MD5)
    }

    /// Compare the `ArchiveFiles` order against the order recovered by
    /// `modtool_formats::game::archive_load_order` for `maindata_dir`.
    pub fn archive_order_matches(&self, maindata_dir: &Path) -> Result<bool, IndexError> {
        let paths = archive_load_order(maindata_dir).map_err(|error| match error {
            GameError::Io { path, source } => IndexError::io(&path, source),
            other => IndexError::ArchiveOrder(other.to_string()),
        })?;
        let discovered: Vec<String> = paths
            .iter()
            .filter_map(|path| path.file_name().and_then(|name| name.to_str()))
            .map(str::to_owned)
            .collect();
        let stored: Vec<String> = self
            .archives
            .iter()
            .map(|archive| archive.file_name.clone())
            .collect();
        Ok(discovered == stored)
    }

    /// Reference counts for the installed 5.5 installation. MD5 and archive
    /// order are separate (they need the files on disk).
    pub fn validate_reference(&self) -> ReferenceValidation {
        let stats = &self.stats;
        let mut checks = Vec::new();
        let mut check = |name: &'static str, expected: String, actual: String| {
            let passed = expected == actual;
            checks.push(ReferenceCheck {
                name,
                expected,
                actual,
                passed,
            });
        };
        check(
            "footer node count (walked nodes + implicit root)",
            "6650774".into(),
            self.footer.node_count.to_string(),
        );
        check(
            "walked nodes (excluding implicit root)",
            "6650773".into(),
            stats.walked_nodes.to_string(),
        );
        check(
            "live records",
            REFERENCE_LIVE_RECORDS.to_string(),
            stats.live_records.to_string(),
        );
        check(
            "tombstones (Flags & 8)",
            REFERENCE_TOMBSTONES.to_string(),
            stats.tombstones.to_string(),
        );
        check(
            "live records without Flags",
            "436094".into(),
            (stats.live_records - stats.resident_records - stats.compressed_records).to_string(),
        );
        check(
            "resident records (Flags & 4)",
            REFERENCE_RESIDENT_RECORDS.to_string(),
            stats.resident_records.to_string(),
        );
        check(
            "compressed records (Flags & 1)",
            REFERENCE_COMPRESSED_RECORDS.to_string(),
            stats.compressed_records.to_string(),
        );
        check(
            "stored records (Flag 1 clear)",
            REFERENCE_STORED_RECORDS.to_string(),
            stats.stored_records.to_string(),
        );
        check(
            "virtual .a7m|member records",
            "695".into(),
            stats.virtual_records.to_string(),
        );
        check(
            "resident buffers",
            REFERENCE_RESIDENT_BUFFERS.to_string(),
            stats.resident_buffers.to_string(),
        );
        check(
            "archives",
            REFERENCE_ARCHIVES.to_string(),
            stats.archives.to_string(),
        );
        check(
            "duplicate paths",
            "0".into(),
            stats.duplicate_paths.to_string(),
        );
        check(
            "LastArchiveFile",
            REFERENCE_LAST_ARCHIVE_FILE.into(),
            self.last_archive_file.clone(),
        );
        let stored_order: Vec<&str> = self
            .archives
            .iter()
            .map(|archive| archive.file_name.as_str())
            .collect();
        check(
            "archive order",
            REFERENCE_ARCHIVE_ORDER.join(","),
            stored_order.join(","),
        );
        let passed = checks.iter().all(|check| check.passed);
        ReferenceValidation { checks, passed }
    }

    // -- path index helpers -------------------------------------------------

    fn find_last(&self, key_lower: &str) -> Option<usize> {
        if self.path_order.is_empty() {
            return None;
        }
        let start = self.lower_bound(key_lower);
        let mut index = start;
        let mut found = None;
        while index < self.path_order.len() {
            let record_index = self.path_order[index] as usize;
            match compare_ascii_lower(&self.records[record_index].path, key_lower) {
                std::cmp::Ordering::Equal => {
                    found = Some(record_index);
                    index += 1;
                }
                std::cmp::Ordering::Greater => break,
                std::cmp::Ordering::Less => index += 1,
            }
        }
        found
    }

    fn lower_bound(&self, key_lower: &str) -> usize {
        self.path_order.partition_point(|&record_index| {
            compare_ascii_lower(&self.records[record_index as usize].path, key_lower)
                == std::cmp::Ordering::Less
        })
    }
}

fn normalize_query(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    for ch in path.chars() {
        match ch {
            '\\' => out.push('/'),
            other => out.push(other.to_ascii_lowercase()),
        }
    }
    out
}

/// Compare `candidate` with an already ASCII-lowercased `key_lower`.
fn compare_ascii_lower(candidate: &str, key_lower: &str) -> std::cmp::Ordering {
    let mut left = candidate.bytes();
    let mut right = key_lower.bytes();
    loop {
        match (left.next(), right.next()) {
            (Some(a), Some(b)) => {
                let a = a.to_ascii_lowercase();
                if a != b {
                    return a.cmp(&b);
                }
            }
            (Some(_), None) => return std::cmp::Ordering::Greater,
            (None, Some(_)) => return std::cmp::Ordering::Less,
            (None, None) => return std::cmp::Ordering::Equal,
        }
    }
}

fn starts_with_ascii_lower(candidate: &str, prefix_lower: &str) -> bool {
    let mut left = candidate.bytes();
    for b in prefix_lower.bytes() {
        match left.next() {
            Some(a) if a.to_ascii_lowercase() == b => {}
            _ => return false,
        }
    }
    true
}

// ---------------------------------------------------------------------------
// Parser
// ---------------------------------------------------------------------------

fn align8(size: u64) -> u64 {
    (size + 7) & !7
}

struct Ids {
    tag_archive_map: u16,
    tag_file_tree: u16,
    tag_archive_files: u16,
    tag_path_map: u16,
    tag_file_map: u16,
    tag_resident_buffers: u16,
    attr_file_name: u16,
    attr_archive_file_index: u16,
    attr_flags: u16,
    attr_position: u16,
    attr_uncompressed_size: u16,
    attr_resident_buffer_index: u16,
    attr_compressed_size: u16,
    attr_modification_time: u16,
    attr_last_archive_file: u16,
    attr_size: u16,
    attr_buffer: u16,
}

impl Ids {
    fn from_dictionaries(
        tag_names: &BTreeMap<u16, String>,
        attr_names: &BTreeMap<u16, String>,
    ) -> Result<Self, IndexError> {
        let mut tag_by_name: BTreeMap<&str, u16> = BTreeMap::new();
        for (id, name) in tag_names {
            tag_by_name.insert(name.as_str(), *id);
        }
        let mut attr_by_name: BTreeMap<&str, u16> = BTreeMap::new();
        for (id, name) in attr_names {
            attr_by_name.insert(name.as_str(), *id);
        }
        let tag = |name: &str| -> Result<u16, IndexError> {
            if name == "None" {
                return Ok(NONE_TAG_ID);
            }
            tag_by_name.get(name).copied().ok_or_else(|| {
                IndexError::malformed(format!("tag {name:?} missing from tag dictionary"))
            })
        };
        let attr = |name: &str| -> Result<u16, IndexError> {
            if name == "KEY" {
                return Ok(KEY_ATTRIBUTE_ID);
            }
            attr_by_name.get(name).copied().ok_or_else(|| {
                IndexError::malformed(format!(
                    "attribute {name:?} missing from attribute dictionary"
                ))
            })
        };
        Ok(Self {
            tag_archive_map: tag("ArchiveMap")?,
            tag_file_tree: tag("FileTree")?,
            tag_archive_files: tag("ArchiveFiles")?,
            tag_path_map: tag("PathMap")?,
            tag_file_map: tag("FileMap")?,
            tag_resident_buffers: tag("ResidentBuffers")?,
            attr_file_name: attr("FileName")?,
            attr_archive_file_index: attr("ArchiveFileIndex")?,
            attr_flags: attr("Flags")?,
            attr_position: attr("Position")?,
            attr_uncompressed_size: attr("UncompressedSize")?,
            attr_resident_buffer_index: attr("ResidentBufferIndex")?,
            attr_compressed_size: attr("CompressedSize")?,
            attr_modification_time: attr("ModificationTime")?,
            attr_last_archive_file: attr("LastArchiveFile")?,
            attr_size: attr("Size")?,
            attr_buffer: attr("Buffer")?,
        })
    }
}

struct ParsedChunk {
    offset: u64,
    size: u32,
    id: u16,
}

struct ChunkReader<R: Read + Seek> {
    reader: R,
    pos: u64,
    stream_end: u64,
    ids: Ids,
    tag_names: BTreeMap<u16, String>,
    attr_names: BTreeMap<u16, String>,
    tag_counts: BTreeMap<String, u64>,
    attr_counts: BTreeMap<String, u64>,
    chunks: u64,
    nodes: u64,
    directories: usize,
}

impl<R: Read + Seek> ChunkReader<R> {
    fn read_exact(&mut self, buf: &mut [u8]) -> Result<(), IndexError> {
        let end = self
            .pos
            .checked_add(buf.len() as u64)
            .ok_or_else(|| IndexError::malformed("offset overflow"))?;
        if end > self.stream_end {
            return Err(IndexError::Truncated {
                offset: self.pos,
                what: "chunk data".into(),
            });
        }
        self.reader
            .read_exact(buf)
            .map_err(|error| IndexError::Malformed(format!("read at {}: {error}", self.pos)))?;
        self.pos = end;
        Ok(())
    }

    fn skip(&mut self, bytes: u64) -> Result<(), IndexError> {
        let end = self
            .pos
            .checked_add(bytes)
            .ok_or_else(|| IndexError::malformed("offset overflow"))?;
        if end > self.stream_end {
            return Err(IndexError::Truncated {
                offset: self.pos,
                what: "skipped chunk data".into(),
            });
        }
        if bytes <= 64 {
            let mut scratch = [0u8; 64];
            self.reader
                .read_exact(&mut scratch[..bytes as usize])
                .map_err(|error| IndexError::Malformed(format!("skip at {}: {error}", self.pos)))?;
        } else {
            self.reader
                .seek(SeekFrom::Start(end))
                .map_err(|error| IndexError::Malformed(format!("seek at {}: {error}", self.pos)))?;
        }
        self.pos = end;
        Ok(())
    }

    fn read_header(&mut self) -> Result<ParsedChunk, IndexError> {
        let offset = self.pos;
        let mut header = [0u8; 8];
        self.read_exact(&mut header)?;
        let size = u32::from_le_bytes([header[0], header[1], header[2], header[3]]);
        let raw_id = u32::from_le_bytes([header[4], header[5], header[6], header[7]]);
        if raw_id > u32::from(u16::MAX) {
            return Err(IndexError::unexpected(
                offset,
                format!("id {raw_id:#x} does not fit a u16"),
            ));
        }
        self.chunks += 1;
        Ok(ParsedChunk {
            offset,
            size,
            id: raw_id as u16,
        })
    }

    fn tag_name(&self, id: u16) -> &str {
        if id == NONE_TAG_ID {
            "None"
        } else {
            self.tag_names.get(&id).map(String::as_str).unwrap_or("?")
        }
    }

    fn attr_name(&self, id: u16) -> &str {
        if id == KEY_ATTRIBUTE_ID {
            "KEY"
        } else {
            self.attr_names.get(&id).map(String::as_str).unwrap_or("?")
        }
    }

    fn count_attr(&mut self, id: u16) {
        let name = self.attr_name(id).to_owned();
        *self.attr_counts.entry(name).or_insert(0) += 1;
    }

    fn count_tag(&mut self, id: u16) {
        let name = self.tag_name(id).to_owned();
        *self.tag_counts.entry(name).or_insert(0) += 1;
    }

    /// Bytes of the current chunk payload (not including padding).
    fn payload_len(&self, chunk: &ParsedChunk) -> u64 {
        chunk.size as u64
    }

    /// Read an attribute payload of `size` bytes and consume its padding.
    fn read_attr_payload(&mut self, chunk: &ParsedChunk) -> Result<Vec<u8>, IndexError> {
        let len = self.payload_len(chunk);
        if len > MAX_ATTRIBUTE_BYTES {
            return Err(IndexError::malformed(format!(
                "attribute {} at {} declares {len} bytes",
                self.attr_name(chunk.id),
                chunk.offset
            )));
        }
        let mut payload = vec![0u8; len as usize];
        if len > 0 {
            self.read_exact(&mut payload)?;
        }
        let padded = align8(len);
        if padded > len {
            self.skip(padded - len)?;
        }
        Ok(payload)
    }

    /// Skip an attribute payload (e.g. the large `Buffer` attribute), returning
    /// the payload's file offset.
    fn skip_attr_payload(&mut self, chunk: &ParsedChunk) -> Result<u64, IndexError> {
        let payload_offset = self.pos;
        let padded = align8(self.payload_len(chunk));
        self.skip(padded)?;
        Ok(payload_offset)
    }

    fn skip_tag_payload(&mut self, chunk: &ParsedChunk) -> Result<(), IndexError> {
        let padded = align8(self.payload_len(chunk));
        if padded > 0 {
            self.skip(padded)?;
        }
        Ok(())
    }

    fn expect_end(&mut self, chunk: ParsedChunk) -> Result<(), IndexError> {
        if chunk.id != 0 {
            return Err(IndexError::unexpected(
                chunk.offset,
                format!("expected END, found id {:#x}", chunk.id),
            ));
        }
        if chunk.size != 0 {
            return Err(IndexError::unexpected(
                chunk.offset,
                format!("END chunk carries size {}", chunk.size),
            ));
        }
        Ok(())
    }

    fn expect_tag(&mut self, expected: u16) -> Result<(), IndexError> {
        let chunk = self.read_header()?;
        if chunk.id != expected {
            return Err(IndexError::unexpected(
                chunk.offset,
                format!(
                    "expected tag {}, found id {:#x}",
                    self.tag_name(expected),
                    chunk.id
                ),
            ));
        }
        self.count_tag(chunk.id);
        self.nodes += 1;
        self.skip_tag_payload(&chunk)
    }

    fn expect_none_tag(&mut self) -> Result<(), IndexError> {
        self.expect_tag(NONE_TAG_ID)
    }
}

fn decode_utf16(payload: &[u8], what: &str, offset: u64) -> Result<String, IndexError> {
    if payload.len() % 2 != 0 {
        return Err(IndexError::malformed(format!(
            "{what} at {offset} has odd UTF-16 byte length {}",
            payload.len()
        )));
    }
    let units: Vec<u16> = payload
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes(*pair))
        .collect();
    String::from_utf16(&units)
        .map_err(|_| IndexError::malformed(format!("{what} at {offset} is not valid UTF-16LE")))
}

fn read_dictionary<R: Read + Seek>(
    reader: &mut R,
    start: u64,
    limit: u64,
    kind: &str,
) -> Result<BTreeMap<u16, String>, IndexError> {
    if limit <= start || limit - start < 4 {
        return Err(IndexError::malformed(format!(
            "{kind} dictionary at {start} has no room before {limit}"
        )));
    }
    let length = (limit - start) as usize;
    let mut bytes = vec![0u8; length];
    reader
        .seek(SeekFrom::Start(start))
        .map_err(|error| IndexError::malformed(format!("seek to {kind} dictionary: {error}")))?;
    reader
        .read_exact(&mut bytes)
        .map_err(|error| IndexError::malformed(format!("read {kind} dictionary: {error}")))?;
    let count = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
    if count > MAX_DICTIONARY_ENTRIES {
        return Err(IndexError::malformed(format!(
            "{kind} dictionary declares {count} entries"
        )));
    }
    let count = count as usize;
    let ids_end = 4usize
        .checked_add(count * 2)
        .ok_or_else(|| IndexError::malformed("dictionary id table overflow"))?;
    if ids_end > bytes.len() {
        return Err(IndexError::malformed(format!(
            "{kind} dictionary id table crosses its section"
        )));
    }
    let mut pos = ids_end;
    let mut entries = BTreeMap::new();
    for i in 0..count {
        let id = u16::from_le_bytes([bytes[4 + i * 2], bytes[5 + i * 2]]);
        let Some(nul) = bytes[pos..].iter().position(|&byte| byte == 0) else {
            return Err(IndexError::malformed(format!(
                "unterminated {kind} dictionary name at {}",
                start + pos as u64
            )));
        };
        let name = std::str::from_utf8(&bytes[pos..pos + nul])
            .map_err(|_| {
                IndexError::malformed(format!(
                    "invalid UTF-8 in {kind} dictionary name at {}",
                    start + pos as u64
                ))
            })?
            .to_owned();
        pos += nul + 1;
        if entries.insert(id, name).is_some() {
            return Err(IndexError::malformed(format!(
                "{kind} dictionary id {id:#x} appears twice"
            )));
        }
    }
    let aligned = align8(pos as u64) as usize;
    if aligned > bytes.len() {
        return Err(IndexError::malformed(format!(
            "{kind} dictionary padding crosses its section"
        )));
    }
    if bytes[pos..aligned].iter().any(|&byte| byte != 0) {
        return Err(IndexError::malformed(format!(
            "{kind} dictionary padding is not zero"
        )));
    }
    Ok(entries)
}

fn parse_stream<R: Read + Seek>(
    reader: &mut R,
    file_size: u64,
    source_path: &Path,
) -> Result<FileDbIndex, IndexError> {
    if file_size < 32 {
        return Err(IndexError::malformed(format!(
            "{source_path:?} is only {file_size} bytes"
        )));
    }
    // Footer: last 24 bytes. `detect_version` looks only at the last 8.
    reader
        .seek(SeekFrom::End(-24))
        .map_err(|error| IndexError::io(source_path, error))?;
    let mut footer_bytes = [0u8; 24];
    reader
        .read_exact(&mut footer_bytes)
        .map_err(|error| IndexError::io(source_path, error))?;
    let tail8 = &footer_bytes[16..24];
    if detect_version(tail8) != FileDbVersion::V3 {
        return Err(IndexError::malformed(
            "file is not a FileDB v3 document (expected 08 00 00 00 fd ff ff ff)",
        ));
    }
    let u32_at = |at: usize| {
        u32::from_le_bytes([
            footer_bytes[at],
            footer_bytes[at + 1],
            footer_bytes[at + 2],
            footer_bytes[at + 3],
        ])
    };
    let footer = FileDbFooter {
        reserved: u32_at(0),
        node_count: u32_at(4),
        tag_table_offset: u32_at(8),
        attribute_table_offset: u32_at(12),
        eight: u32_at(16),
        sentinel: i32::from_le_bytes([
            footer_bytes[20],
            footer_bytes[21],
            footer_bytes[22],
            footer_bytes[23],
        ]),
    };
    if footer.sentinel != -3 {
        return Err(IndexError::malformed(format!(
            "unexpected v3 sentinel {}",
            footer.sentinel
        )));
    }
    let footer_offset = file_size - 24;
    let tag_off = u64::from(footer.tag_table_offset);
    let attr_off = u64::from(footer.attribute_table_offset);
    if tag_off > attr_off || attr_off > footer_offset {
        return Err(IndexError::malformed(format!(
            "dictionary offsets {tag_off}/{attr_off} are outside the footer offset {footer_offset}"
        )));
    }
    let tag_names = read_dictionary(reader, tag_off, attr_off, "tag")?;
    let attr_names = read_dictionary(reader, attr_off, footer_offset, "attribute")?;
    let ids = Ids::from_dictionaries(&tag_names, &attr_names)?;

    reader
        .seek(SeekFrom::Start(0))
        .map_err(|error| IndexError::io(source_path, error))?;
    let mut parser = ChunkReader {
        reader,
        pos: 0,
        stream_end: tag_off,
        ids,
        tag_names,
        attr_names,
        tag_counts: BTreeMap::new(),
        attr_counts: BTreeMap::new(),
        chunks: 0,
        nodes: 0,
        directories: 0,
    };

    let mut parsed = ParsedIndex::default();
    parser.expect_tag(parser.ids.tag_archive_map)?;
    parser.expect_tag(parser.ids.tag_file_tree)?;
    parse_file_tree(&mut parser, &mut parsed)?;
    // ArchiveMap children after FileTree: ArchiveFiles, LastArchiveFile,
    // ResidentBuffers in the shipped order; accepted in any order.
    let mut saw_archive_files = false;
    let mut saw_resident_buffers = false;
    let mut last_archive_file: Option<String> = None;
    loop {
        let chunk = parser.read_header()?;
        if chunk.id == 0 {
            parser.expect_end(chunk)?;
            break;
        }
        if chunk.id == parser.ids.tag_archive_files {
            if saw_archive_files {
                return Err(IndexError::unexpected(
                    chunk.offset,
                    "duplicate ArchiveFiles section",
                ));
            }
            saw_archive_files = true;
            parser.count_tag(chunk.id);
            parser.nodes += 1;
            parser.skip_tag_payload(&chunk)?;
            parse_archive_files(&mut parser, &mut parsed)?;
        } else if chunk.id == parser.ids.tag_resident_buffers {
            if saw_resident_buffers {
                return Err(IndexError::unexpected(
                    chunk.offset,
                    "duplicate ResidentBuffers section",
                ));
            }
            saw_resident_buffers = true;
            parser.count_tag(chunk.id);
            parser.nodes += 1;
            parser.skip_tag_payload(&chunk)?;
            parse_resident_buffers(&mut parser, &mut parsed)?;
        } else if chunk.id == parser.ids.attr_last_archive_file {
            parser.count_attr(chunk.id);
            parser.nodes += 1;
            let payload = parser.read_attr_payload(&chunk)?;
            last_archive_file = Some(decode_utf16(&payload, "LastArchiveFile", chunk.offset)?);
        } else {
            return Err(IndexError::unexpected(
                chunk.offset,
                format!(
                    "unexpected ArchiveMap child id {:#x} ({})",
                    chunk.id,
                    parser.attr_name(chunk.id)
                ),
            ));
        }
    }
    // Implicit root END.
    let root_end = parser.read_header()?;
    parser.expect_end(root_end)?;
    if parser.pos != tag_off {
        if parser.pos > tag_off {
            return Err(IndexError::malformed(format!(
                "node stream ended at {} past the tag dictionary at {tag_off}",
                parser.pos
            )));
        }
        let remaining = (tag_off - parser.pos) as usize;
        let mut padding = vec![0u8; remaining];
        parser.reader.read_exact(&mut padding).map_err(|error| {
            IndexError::malformed(format!("reading padding before dictionaries: {error}"))
        })?;
        if padding.iter().any(|&byte| byte != 0) {
            return Err(IndexError::malformed(format!(
                "non-zero bytes between the root END at {} and the tag dictionary at {tag_off}",
                parser.pos
            )));
        }
        parser.pos = tag_off;
    }
    let walked_nodes = parser.nodes;
    if walked_nodes + 1 != u64::from(footer.node_count) {
        return Err(IndexError::malformed(format!(
            "footer node count {} does not equal walked nodes {} + 1 implicit root",
            footer.node_count, walked_nodes
        )));
    }
    if last_archive_file.is_none() {
        return Err(IndexError::malformed(
            "archive index has no LastArchiveFile",
        ));
    }
    let last_archive_file = last_archive_file.unwrap();
    if !saw_archive_files {
        return Err(IndexError::malformed(
            "archive index has no ArchiveFiles section",
        ));
    }
    if !saw_resident_buffers {
        return Err(IndexError::malformed(
            "archive index has no ResidentBuffers section",
        ));
    }

    // Build the sorted path index and stats.
    let records = parsed.records;
    let mut path_order: Vec<u32> = (0..records.len() as u32).collect();
    path_order.sort_unstable_by(|&left, &right| {
        compare_ascii_lower(&records[left as usize].path, &records[right as usize].path)
            .then_with(|| left.cmp(&right))
    });
    let mut duplicate_paths = 0usize;
    for pair in path_order.windows(2) {
        let a = &records[pair[0] as usize].path;
        let b = &records[pair[1] as usize].path;
        if compare_ascii_lower(a, &b.to_ascii_lowercase()) == std::cmp::Ordering::Equal {
            duplicate_paths += 1;
        }
    }
    let mut stats = IndexStats {
        file_size,
        footer,
        walked_nodes,
        chunks: parser.chunks,
        directories: parser.directories,
        records: records.len(),
        live_records: 0,
        tombstones: 0,
        resident_records: 0,
        compressed_records: 0,
        stored_records: 0,
        virtual_records: 0,
        records_without_archive_index: 0,
        records_without_position: 0,
        records_without_sizes: 0,
        total_uncompressed_live: 0,
        archives: parsed.archives.len(),
        resident_buffers: parsed.resident_buffers.len(),
        resident_buffer_bytes: 0,
        duplicate_paths,
        records_per_archive: vec![0; parsed.archives.len()],
        tag_counts: parser.tag_counts,
        attribute_counts: parser.attr_counts,
    };
    for buffer in &parsed.resident_buffers {
        stats.resident_buffer_bytes += u64::from(buffer.size);
    }
    for entry in &records {
        if let Some(slot) = stats
            .records_per_archive
            .get_mut(entry.archive_index as usize)
        {
            *slot += 1;
        }
        if entry.archive_index == 0 && entry.attribute_mask & attr_mask::ARCHIVE_FILE_INDEX == 0 {
            stats.records_without_archive_index += 1;
        }
        if entry.attribute_mask & attr_mask::POSITION == 0 {
            stats.records_without_position += 1;
        }
        if entry.attribute_mask & attr_mask::COMPRESSED_SIZE == 0
            || entry.attribute_mask & attr_mask::UNCOMPRESSED_SIZE == 0
        {
            stats.records_without_sizes += 1;
        }
        if entry.is_deleted() {
            stats.tombstones += 1;
            continue;
        }
        stats.live_records += 1;
        stats.total_uncompressed_live += entry.uncompressed_size;
        if entry.is_resident() {
            stats.resident_records += 1;
        }
        if entry.is_compressed() {
            stats.compressed_records += 1;
        } else {
            stats.stored_records += 1;
        }
        if entry.is_virtual() {
            stats.virtual_records += 1;
        }
    }
    let resident_payloads = vec![None; parsed.resident_buffers.len()];
    Ok(FileDbIndex {
        footer,
        archives: parsed.archives,
        last_archive_file,
        resident_buffers: parsed.resident_buffers,
        records,
        path_order,
        stats,
        source_path: None,
        resident_payloads,
    })
}

#[derive(Default)]
struct ParsedIndex {
    archives: Vec<ArchiveFile>,
    resident_buffers: Vec<ResidentBuffer>,
    records: Vec<FileEntry>,
}

fn parse_file_tree<R: Read + Seek>(
    parser: &mut ChunkReader<R>,
    parsed: &mut ParsedIndex,
) -> Result<(), IndexError> {
    let mut dir_stack: Vec<String> = Vec::new();
    loop {
        let chunk = parser.read_header()?;
        if chunk.id == 0 {
            return parser.expect_end(chunk);
        }
        if chunk.id == parser.ids.tag_path_map {
            parser.count_tag(chunk.id);
            parser.nodes += 1;
            parser.skip_tag_payload(&chunk)?;
            parse_path_map(parser, parsed, &mut dir_stack)?;
        } else if chunk.id == parser.ids.tag_file_map {
            parser.count_tag(chunk.id);
            parser.nodes += 1;
            parser.skip_tag_payload(&chunk)?;
            let dir = dir_stack.join("/");
            parse_file_map(parser, parsed, &dir)?;
        } else {
            return Err(IndexError::unexpected(
                chunk.offset,
                format!(
                    "expected PathMap, FileMap or END in FileTree, found id {:#x} ({})",
                    chunk.id,
                    parser.tag_name(chunk.id)
                ),
            ));
        }
    }
}

fn parse_path_map<R: Read + Seek>(
    parser: &mut ChunkReader<R>,
    parsed: &mut ParsedIndex,
    dir_stack: &mut Vec<String>,
) -> Result<(), IndexError> {
    loop {
        let chunk = parser.read_header()?;
        if chunk.id == 0 {
            return parser.expect_end(chunk);
        }
        if chunk.id != KEY_ATTRIBUTE_ID {
            return Err(IndexError::unexpected(
                chunk.offset,
                format!(
                    "expected KEY or END in PathMap, found id {:#x} ({})",
                    chunk.id,
                    parser.tag_name(chunk.id)
                ),
            ));
        }
        parser.count_attr(chunk.id);
        parser.nodes += 1;
        let payload = parser.read_attr_payload(&chunk)?;
        let name = decode_utf16(&payload, "PathMap KEY", chunk.offset)?;
        if name.is_empty() || name.contains('/') || name.contains('\\') {
            return Err(IndexError::unexpected(
                chunk.offset,
                format!("invalid path segment {name:?}"),
            ));
        }
        parser.expect_none_tag()?;
        parser.directories += 1;
        dir_stack.push(name);
        let result = parse_dir_body(parser, parsed, dir_stack);
        dir_stack.pop();
        result?;
    }
}

fn parse_dir_body<R: Read + Seek>(
    parser: &mut ChunkReader<R>,
    parsed: &mut ParsedIndex,
    dir_stack: &mut Vec<String>,
) -> Result<(), IndexError> {
    loop {
        let chunk = parser.read_header()?;
        if chunk.id == 0 {
            return parser.expect_end(chunk);
        }
        if chunk.id == parser.ids.tag_path_map {
            parser.count_tag(chunk.id);
            parser.nodes += 1;
            parser.skip_tag_payload(&chunk)?;
            parse_path_map(parser, parsed, dir_stack)?;
        } else if chunk.id == parser.ids.tag_file_map {
            parser.count_tag(chunk.id);
            parser.nodes += 1;
            parser.skip_tag_payload(&chunk)?;
            let dir = dir_stack.join("/");
            parse_file_map(parser, parsed, &dir)?;
        } else {
            return Err(IndexError::unexpected(
                chunk.offset,
                format!(
                    "expected PathMap, FileMap or END in directory, found id {:#x} ({})",
                    chunk.id,
                    parser.tag_name(chunk.id)
                ),
            ));
        }
    }
}

fn parse_file_map<R: Read + Seek>(
    parser: &mut ChunkReader<R>,
    parsed: &mut ParsedIndex,
    dir: &str,
) -> Result<(), IndexError> {
    loop {
        let chunk = parser.read_header()?;
        if chunk.id == 0 {
            return parser.expect_end(chunk);
        }
        if chunk.id != KEY_ATTRIBUTE_ID {
            return Err(IndexError::unexpected(
                chunk.offset,
                format!(
                    "expected KEY or END in FileMap, found id {:#x} ({})",
                    chunk.id,
                    parser.tag_name(chunk.id)
                ),
            ));
        }
        parser.count_attr(chunk.id);
        parser.nodes += 1;
        let payload = parser.read_attr_payload(&chunk)?;
        let file_key = decode_utf16(&payload, "FileMap KEY", chunk.offset)?;
        parser.expect_none_tag()?;
        let mut entry = parse_record_attrs(parser, chunk.offset)?;
        let expected = if dir.is_empty() {
            file_key.clone()
        } else {
            format!("{dir}/{file_key}")
        };
        if entry.path != expected {
            return Err(IndexError::malformed(format!(
                "record at {}: FileName {:?} does not match tree path {:?}",
                chunk.offset, entry.path, expected
            )));
        }
        // Keep the record key as the canonical path: it is the same string.
        entry.path.shrink_to_fit();
        parsed.records.push(entry);
    }
}

fn parse_record_attrs<R: Read + Seek>(
    parser: &mut ChunkReader<R>,
    record_offset: u64,
) -> Result<FileEntry, IndexError> {
    let mut path: Option<String> = None;
    let mut archive_index = 0u32;
    let mut position = 0u64;
    let mut compressed_size = 0u64;
    let mut uncompressed_size = 0u64;
    let mut modification_time = 0u64;
    let mut flags = 0u32;
    let mut resident_buffer_index = None;
    let mut mask = 0u16;
    loop {
        let chunk = parser.read_header()?;
        if chunk.id == 0 {
            parser.expect_end(chunk)?;
            break;
        }
        if chunk.id == parser.ids.attr_file_name {
            parser.count_attr(chunk.id);
            parser.nodes += 1;
            let payload = parser.read_attr_payload(&chunk)?;
            path = Some(decode_utf16(&payload, "FileName", chunk.offset)?);
            mask |= attr_mask::FILE_NAME;
        } else if chunk.id == parser.ids.attr_archive_file_index {
            parser.count_attr(chunk.id);
            parser.nodes += 1;
            let payload = parser.read_attr_payload(&chunk)?;
            archive_index = read_u32_attr(&payload, "ArchiveFileIndex", chunk.offset)?;
            mask |= attr_mask::ARCHIVE_FILE_INDEX;
        } else if chunk.id == parser.ids.attr_flags {
            parser.count_attr(chunk.id);
            parser.nodes += 1;
            let payload = parser.read_attr_payload(&chunk)?;
            flags = read_u32_attr(&payload, "Flags", chunk.offset)?;
            mask |= attr_mask::FLAGS;
        } else if chunk.id == parser.ids.attr_position {
            parser.count_attr(chunk.id);
            parser.nodes += 1;
            let payload = parser.read_attr_payload(&chunk)?;
            position = read_u64_attr(&payload, "Position", chunk.offset)?;
            mask |= attr_mask::POSITION;
        } else if chunk.id == parser.ids.attr_compressed_size {
            parser.count_attr(chunk.id);
            parser.nodes += 1;
            let payload = parser.read_attr_payload(&chunk)?;
            compressed_size = read_u64_attr(&payload, "CompressedSize", chunk.offset)?;
            mask |= attr_mask::COMPRESSED_SIZE;
        } else if chunk.id == parser.ids.attr_uncompressed_size {
            parser.count_attr(chunk.id);
            parser.nodes += 1;
            let payload = parser.read_attr_payload(&chunk)?;
            uncompressed_size = read_u64_attr(&payload, "UncompressedSize", chunk.offset)?;
            mask |= attr_mask::UNCOMPRESSED_SIZE;
        } else if chunk.id == parser.ids.attr_modification_time {
            parser.count_attr(chunk.id);
            parser.nodes += 1;
            let payload = parser.read_attr_payload(&chunk)?;
            modification_time = read_u64_attr(&payload, "ModificationTime", chunk.offset)?;
            mask |= attr_mask::MODIFICATION_TIME;
        } else if chunk.id == parser.ids.attr_resident_buffer_index {
            parser.count_attr(chunk.id);
            parser.nodes += 1;
            let payload = parser.read_attr_payload(&chunk)?;
            resident_buffer_index = Some(read_u32_attr(
                &payload,
                "ResidentBufferIndex",
                chunk.offset,
            )?);
            mask |= attr_mask::RESIDENT_BUFFER_INDEX;
        } else {
            return Err(IndexError::unexpected(
                chunk.offset,
                format!(
                    "unknown attribute {:#x} ({}) in file record at {record_offset}",
                    chunk.id,
                    parser.attr_name(chunk.id)
                ),
            ));
        }
    }
    let Some(path) = path else {
        return Err(IndexError::malformed(format!(
            "file record at {record_offset} has no FileName attribute"
        )));
    };
    if path.is_empty() {
        return Err(IndexError::malformed(format!(
            "file record at {record_offset} has an empty FileName"
        )));
    }
    Ok(FileEntry {
        path,
        archive_index,
        position,
        compressed_size,
        uncompressed_size,
        modification_time,
        flags,
        resident_buffer_index,
        attribute_mask: mask,
    })
}

fn read_u32_attr(payload: &[u8], name: &str, offset: u64) -> Result<u32, IndexError> {
    if payload.len() != 4 {
        return Err(IndexError::malformed(format!(
            "{name} at {offset} has {} bytes, expected 4",
            payload.len()
        )));
    }
    Ok(u32::from_le_bytes([
        payload[0], payload[1], payload[2], payload[3],
    ]))
}

fn read_u64_attr(payload: &[u8], name: &str, offset: u64) -> Result<u64, IndexError> {
    if payload.len() != 8 {
        return Err(IndexError::malformed(format!(
            "{name} at {offset} has {} bytes, expected 8",
            payload.len()
        )));
    }
    Ok(u64::from_le_bytes([
        payload[0], payload[1], payload[2], payload[3], payload[4], payload[5], payload[6],
        payload[7],
    ]))
}

fn parse_archive_files<R: Read + Seek>(
    parser: &mut ChunkReader<R>,
    parsed: &mut ParsedIndex,
) -> Result<(), IndexError> {
    loop {
        let chunk = parser.read_header()?;
        if chunk.id == 0 {
            return parser.expect_end(chunk);
        }
        if chunk.id != NONE_TAG_ID {
            return Err(IndexError::unexpected(
                chunk.offset,
                format!(
                    "expected None entry in ArchiveFiles, found id {:#x} ({})",
                    chunk.id,
                    parser.tag_name(chunk.id)
                ),
            ));
        }
        parser.count_tag(chunk.id);
        parser.nodes += 1;
        parser.skip_tag_payload(&chunk)?;
        let mut keys: Vec<Vec<u8>> = Vec::new();
        loop {
            let attr = parser.read_header()?;
            if attr.id == 0 {
                parser.expect_end(attr)?;
                break;
            }
            if attr.id != KEY_ATTRIBUTE_ID {
                return Err(IndexError::unexpected(
                    attr.offset,
                    format!(
                        "expected KEY in ArchiveFiles entry, found id {:#x} ({})",
                        attr.id,
                        parser.attr_name(attr.id)
                    ),
                ));
            }
            parser.count_attr(attr.id);
            parser.nodes += 1;
            keys.push(parser.read_attr_payload(&attr)?);
        }
        if keys.is_empty() {
            return Err(IndexError::malformed(format!(
                "ArchiveFiles entry at {} has no name key",
                chunk.offset
            )));
        }
        let path = decode_utf16(&keys[0], "ArchiveFiles name", chunk.offset)?;
        let file_name = path
            .rsplit('/')
            .next()
            .filter(|name| !name.is_empty())
            .ok_or_else(|| {
                IndexError::malformed(format!("ArchiveFiles entry {path:?} has no file name"))
            })?
            .to_owned();
        let marker = keys.get(1).cloned().unwrap_or_default();
        parsed.archives.push(ArchiveFile {
            path,
            file_name,
            marker,
        });
    }
}

fn parse_resident_buffers<R: Read + Seek>(
    parser: &mut ChunkReader<R>,
    parsed: &mut ParsedIndex,
) -> Result<(), IndexError> {
    loop {
        let chunk = parser.read_header()?;
        if chunk.id == 0 {
            return parser.expect_end(chunk);
        }
        if chunk.id != NONE_TAG_ID {
            return Err(IndexError::unexpected(
                chunk.offset,
                format!(
                    "expected None entry in ResidentBuffers, found id {:#x} ({})",
                    chunk.id,
                    parser.tag_name(chunk.id)
                ),
            ));
        }
        parser.count_tag(chunk.id);
        parser.nodes += 1;
        parser.skip_tag_payload(&chunk)?;
        let mut size: Option<u32> = None;
        let mut buffer: Option<(u64, u32)> = None;
        loop {
            let attr = parser.read_header()?;
            if attr.id == 0 {
                parser.expect_end(attr)?;
                break;
            }
            if attr.id == parser.ids.attr_size {
                parser.count_attr(attr.id);
                parser.nodes += 1;
                let payload = parser.read_attr_payload(&attr)?;
                size = Some(read_u32_attr(&payload, "Size", attr.offset)?);
            } else if attr.id == parser.ids.attr_buffer {
                parser.count_attr(attr.id);
                parser.nodes += 1;
                let offset = parser.skip_attr_payload(&attr)?;
                buffer = Some((offset, attr.size));
            } else {
                return Err(IndexError::unexpected(
                    attr.offset,
                    format!(
                        "unexpected attribute {:#x} ({}) in ResidentBuffers entry",
                        attr.id,
                        parser.attr_name(attr.id)
                    ),
                ));
            }
        }
        let size = size.ok_or_else(|| {
            IndexError::malformed(format!(
                "ResidentBuffers entry at {} has no Size",
                chunk.offset
            ))
        })?;
        let (file_offset, buffer_len) = buffer.ok_or_else(|| {
            IndexError::malformed(format!(
                "ResidentBuffers entry at {} has no Buffer",
                chunk.offset
            ))
        })?;
        if size != buffer_len {
            return Err(IndexError::malformed(format!(
                "ResidentBuffers entry at {}: Size {size} != Buffer length {buffer_len}",
                chunk.offset
            )));
        }
        parsed
            .resident_buffers
            .push(ResidentBuffer { size, file_offset });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compare_and_normalize_helpers() {
        assert_eq!(normalize_query("Data\\Config\\X.XML"), "data/config/x.xml");
        assert!(starts_with_ascii_lower("Data/Config/X", "data/config"));
        assert!(!starts_with_ascii_lower(
            "data/configuration",
            "data/config/"
        ));
        assert_eq!(
            compare_ascii_lower("Data/Config", "data/config"),
            std::cmp::Ordering::Equal
        );
    }
}
