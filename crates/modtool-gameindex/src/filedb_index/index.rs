//! "Finding files and reading their bytes."

use super::*;

/// Parsed `maindata/file.db` index.
#[derive(Debug, Clone)]
pub struct FileDbIndex {
    pub(super) footer: FileDbFooter,
    pub(super) archives: Vec<ArchiveFile>,
    pub(super) last_archive_file: String,
    pub(super) resident_buffers: Vec<ResidentBuffer>,
    pub(super) records: Vec<FileEntry>,
    /// Record indices sorted by ASCII-lowercased path (ties by file order).
    pub(super) path_order: Vec<u32>,
    pub(super) stats: IndexStats,
    pub(super) source_path: Option<PathBuf>,
    /// Resident buffer payloads kept in memory only when the index was parsed
    /// from a byte slice (tests/fixtures); file-backed indexes seek instead.
    pub(super) resident_payloads: Vec<Option<Vec<u8>>>,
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

pub(super) fn normalize_query(path: &str) -> String {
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
pub(super) fn compare_ascii_lower(candidate: &str, key_lower: &str) -> std::cmp::Ordering {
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

pub(super) fn starts_with_ascii_lower(candidate: &str, prefix_lower: &str) -> bool {
    let mut left = candidate.bytes();
    for b in prefix_lower.bytes() {
        match left.next() {
            Some(a) if a.to_ascii_lowercase() == b => {}
            _ => return false,
        }
    }
    true
}
