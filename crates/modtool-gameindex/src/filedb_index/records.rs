//! "Errors, archives and file records."

use super::*;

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
    pub(super) fn malformed(message: impl Into<String>) -> Self {
        Self::Malformed(message.into())
    }

    pub(super) fn unexpected(offset: u64, what: impl Into<String>) -> Self {
        Self::UnexpectedChunk {
            offset,
            what: what.into(),
        }
    }

    pub(super) fn io(path: &Path, source: std::io::Error) -> Self {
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
