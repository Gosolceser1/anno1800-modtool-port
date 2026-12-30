//! Reads the node stream chunk by chunk, with the names of its dictionaries.

use super::*;

pub(super) fn align8(size: u64) -> u64 {
    (size + 7) & !7
}

pub(super) struct Ids {
    pub(super) tag_archive_map: u16,
    pub(super) tag_file_tree: u16,
    pub(super) tag_archive_files: u16,
    pub(super) tag_path_map: u16,
    pub(super) tag_file_map: u16,
    pub(super) tag_resident_buffers: u16,
    pub(super) attr_file_name: u16,
    pub(super) attr_archive_file_index: u16,
    pub(super) attr_flags: u16,
    pub(super) attr_position: u16,
    pub(super) attr_uncompressed_size: u16,
    pub(super) attr_resident_buffer_index: u16,
    pub(super) attr_compressed_size: u16,
    pub(super) attr_modification_time: u16,
    pub(super) attr_last_archive_file: u16,
    pub(super) attr_size: u16,
    pub(super) attr_buffer: u16,
}

impl Ids {
    pub(super) fn from_dictionaries(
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

pub(super) struct ParsedChunk {
    pub(super) offset: u64,
    pub(super) size: u32,
    pub(super) id: u16,
}

pub(super) struct ChunkReader<R: Read + Seek> {
    pub(super) reader: R,
    pub(super) pos: u64,
    pub(super) stream_end: u64,
    pub(super) ids: Ids,
    pub(super) tag_names: BTreeMap<u16, String>,
    pub(super) attr_names: BTreeMap<u16, String>,
    pub(super) tag_counts: BTreeMap<String, u64>,
    pub(super) attr_counts: BTreeMap<String, u64>,
    pub(super) chunks: u64,
    pub(super) nodes: u64,
    pub(super) directories: usize,
}

impl<R: Read + Seek> ChunkReader<R> {
    pub(super) fn read_exact(&mut self, buf: &mut [u8]) -> Result<(), IndexError> {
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

    pub(super) fn skip(&mut self, bytes: u64) -> Result<(), IndexError> {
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

    pub(super) fn read_header(&mut self) -> Result<ParsedChunk, IndexError> {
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

    pub(super) fn tag_name(&self, id: u16) -> &str {
        if id == NONE_TAG_ID {
            "None"
        } else {
            self.tag_names.get(&id).map(String::as_str).unwrap_or("?")
        }
    }

    pub(super) fn attr_name(&self, id: u16) -> &str {
        if id == KEY_ATTRIBUTE_ID {
            "KEY"
        } else {
            self.attr_names.get(&id).map(String::as_str).unwrap_or("?")
        }
    }

    pub(super) fn count_attr(&mut self, id: u16) {
        let name = self.attr_name(id).to_owned();
        *self.attr_counts.entry(name).or_insert(0) += 1;
    }

    pub(super) fn count_tag(&mut self, id: u16) {
        let name = self.tag_name(id).to_owned();
        *self.tag_counts.entry(name).or_insert(0) += 1;
    }

    /// Bytes of the current chunk payload (not including padding).
    pub(super) fn payload_len(&self, chunk: &ParsedChunk) -> u64 {
        chunk.size as u64
    }

    /// Read an attribute payload of `size` bytes and consume its padding.
    pub(super) fn read_attr_payload(&mut self, chunk: &ParsedChunk) -> Result<Vec<u8>, IndexError> {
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
    pub(super) fn skip_attr_payload(&mut self, chunk: &ParsedChunk) -> Result<u64, IndexError> {
        let payload_offset = self.pos;
        let padded = align8(self.payload_len(chunk));
        self.skip(padded)?;
        Ok(payload_offset)
    }

    pub(super) fn skip_tag_payload(&mut self, chunk: &ParsedChunk) -> Result<(), IndexError> {
        let padded = align8(self.payload_len(chunk));
        if padded > 0 {
            self.skip(padded)?;
        }
        Ok(())
    }

    pub(super) fn expect_end(&mut self, chunk: ParsedChunk) -> Result<(), IndexError> {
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

    pub(super) fn expect_tag(&mut self, expected: u16) -> Result<(), IndexError> {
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

    pub(super) fn expect_none_tag(&mut self) -> Result<(), IndexError> {
        self.expect_tag(NONE_TAG_ID)
    }
}

pub(super) fn decode_utf16(payload: &[u8], what: &str, offset: u64) -> Result<String, IndexError> {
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

pub(super) fn read_dictionary<R: Read + Seek>(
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
