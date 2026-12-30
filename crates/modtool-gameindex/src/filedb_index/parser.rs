//! The parts of the index: file tree, records, archives and buffers.

use super::reader::*;
use super::*;

pub(super) fn parse_stream<R: Read + Seek>(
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
    pub(super) archives: Vec<ArchiveFile>,
    pub(super) resident_buffers: Vec<ResidentBuffer>,
    pub(super) records: Vec<FileEntry>,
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
