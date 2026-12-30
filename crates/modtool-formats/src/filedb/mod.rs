//! Reads and writes FileDB documents.
//!
//! FileDB v1 is the format used by every bundled `.a7tinfo` file and by the
//! `gamedata.data` payload inside every bundled `.a7t` map template. The parser
//! is a clean-room implementation from the recovered format observations and
//! has been checked against all 24 supplied metadata files.
//!
//! Versions 2 and 3 share the newer layout (`parse_modern`).

// Keep to the declared MSRV; `slice::as_chunks` is newer than Rust 1.88.
#![allow(clippy::chunks_exact_to_as_chunks)]

mod encode;
mod types;

use std::collections::BTreeMap;

use serde::Serialize;
use thiserror::Error;

pub use encode::write_7bit;
pub use types::*;

const NONE_TAG_ID: u16 = 1;
const NONE_ATTRIBUTE_ID: u16 = 0x8000;
const ATTRIBUTE_ID_BASE: u16 = 0x8000;
const V2_MAGIC: [u8; 8] = [8, 0, 0, 0, 0xfe, 0xff, 0xff, 0xff];
const V3_MAGIC: [u8; 8] = [8, 0, 0, 0, 0xfd, 0xff, 0xff, 0xff];

#[derive(Debug, Clone)]
pub struct FileDbDocument {
    version: FileDbVersion,
    file_size: usize,
    /// FileDB v3 has an extra two-u32 footer prefix before the dictionary
    /// offsets; preserve it for a byte-exact round-trip (v2 has none).
    v3_prefix: Option<[u32; 2]>,
    tag_dictionary: Vec<FileDbNameId>,
    attribute_dictionary: Vec<FileDbNameId>,
    roots: Vec<FileDbNode>,
    pub node_count: usize,
    pub tag_count: usize,
    pub attribute_count: usize,
}

impl FileDbDocument {
    pub fn parse(data: &[u8]) -> Result<Self, FileDbError> {
        Self::parse_with_limits(data, FileDbLimits::default())
    }

    pub fn parse_with_limits(data: &[u8], limits: FileDbLimits) -> Result<Self, FileDbError> {
        let version = detect_version(data);
        match version {
            FileDbVersion::V1 => Self::parse_v1(data, limits),
            FileDbVersion::V2 | FileDbVersion::V3 => Self::parse_modern(data, version, limits),
        }
    }

    fn parse_v1(data: &[u8], limits: FileDbLimits) -> Result<Self, FileDbError> {
        if data.len() < 8 {
            return Err(FileDbError::TooShort { actual: data.len() });
        }
        let dictionary_end = data.len() - 4;
        let dictionary_offset =
            u32::from_le_bytes(data[data.len() - 4..].try_into().expect("4-byte footer")) as usize;
        if dictionary_offset > dictionary_end {
            return Err(FileDbError::BadDictionaryOffset {
                offset: dictionary_offset,
                end: dictionary_end,
            });
        }

        let mut cursor = dictionary_offset;
        let (tag_names_raw, tag_dictionary) = parse_dictionary(
            data,
            &mut cursor,
            dictionary_end,
            "tag",
            limits.max_dictionary_entries,
        )?;
        let (attr_names_raw, attribute_dictionary) = parse_dictionary(
            data,
            &mut cursor,
            dictionary_end,
            "attribute",
            limits.max_dictionary_entries,
        )?;
        if cursor != dictionary_end {
            return Err(FileDbError::DictionaryLength {
                actual: cursor,
                expected: dictionary_end,
            });
        }

        let mut tag_names: BTreeMap<u16, String> = tag_names_raw.into_iter().collect();
        tag_names
            .entry(NONE_TAG_ID)
            .or_insert_with(|| "None".to_owned());
        let mut attribute_names: BTreeMap<u16, String> = attr_names_raw.into_iter().collect();
        attribute_names
            .entry(NONE_ATTRIBUTE_ID)
            .or_insert_with(|| "None".to_owned());

        let mut roots: Vec<FileDbNode> = Vec::new();
        let mut stack: Vec<FileDbTag> = Vec::new();
        let mut pos = 0usize;
        let mut node_count = 0usize;
        let mut tag_count = 0usize;
        let mut attribute_count = 0usize;

        while pos < dictionary_offset {
            if dictionary_offset - pos < 2 {
                return Err(FileDbError::Truncated {
                    what: "node id",
                    offset: pos,
                });
            }
            let id = u16::from_le_bytes([data[pos], data[pos + 1]]);
            pos += 2;
            if id == 0 {
                if let Some(closed) = stack.pop() {
                    attach_node(&mut roots, &mut stack, FileDbNode::Tag(closed));
                } else {
                    if let Some(relative) = data[pos..dictionary_offset]
                        .iter()
                        .position(|&byte| byte != 0)
                    {
                        return Err(FileDbError::TrailingBytes {
                            offset: pos + relative,
                        });
                    }
                    break;
                }
            } else if id >= ATTRIBUTE_ID_BASE {
                let (length, next) = read_7bit(data, pos, dictionary_offset)
                    .map_err(|_| FileDbError::Invalid7BitInteger { offset: pos })?;
                pos = next;
                let length = usize::try_from(length).unwrap_or(usize::MAX);
                if length > limits.max_attribute_bytes {
                    return Err(FileDbError::AttributeTooLarge {
                        offset: pos,
                        size: length,
                        limit: limits.max_attribute_bytes,
                    });
                }
                if length > dictionary_offset - pos {
                    return Err(FileDbError::Truncated {
                        what: "attribute value",
                        offset: pos,
                    });
                }
                node_count += 1;
                check_node_limit(node_count, limits.max_nodes)?;
                attribute_count += 1;
                let attribute = FileDbAttribute {
                    id,
                    name: attribute_names
                        .get(&id)
                        .cloned()
                        .unwrap_or_else(|| format!("a_{id}")),
                    value: data[pos..pos + length].to_vec(),
                };
                pos += length;
                attach_node(&mut roots, &mut stack, FileDbNode::Attribute(attribute));
            } else {
                if stack.len() >= limits.max_depth {
                    return Err(FileDbError::TooDeep {
                        limit: limits.max_depth,
                    });
                }
                node_count += 1;
                check_node_limit(node_count, limits.max_nodes)?;
                tag_count += 1;
                stack.push(FileDbTag {
                    id,
                    name: tag_names
                        .get(&id)
                        .cloned()
                        .unwrap_or_else(|| format!("t_{id}")),
                    children: Vec::new(),
                });
            }
        }

        if let Some(unclosed) = stack.last() {
            let _ = unclosed;
            return Err(FileDbError::UnclosedTags { depth: stack.len() });
        }

        Ok(Self {
            version: FileDbVersion::V1,
            file_size: data.len(),
            v3_prefix: None,
            tag_dictionary,
            attribute_dictionary,
            roots,
            node_count,
            tag_count,
            attribute_count,
        })
    }

    fn parse_modern(
        data: &[u8],
        version: FileDbVersion,
        limits: FileDbLimits,
    ) -> Result<Self, FileDbError> {
        let version_number = version.number();
        let malformed = |reason: String| FileDbError::MalformedModern {
            version: version_number,
            reason,
        };
        if data.len() < 32 {
            return Err(FileDbError::TooShort { actual: data.len() });
        }
        let footer = data.len() - 16;
        if data[data.len() - 8..] != V2_MAGIC && data[data.len() - 8..] != V3_MAGIC {
            return Err(malformed("modern FileDB magic changed during parse".into()));
        }
        let tag_dictionary_offset =
            u32::from_le_bytes(data[footer..footer + 4].try_into().unwrap()) as usize;
        let attribute_dictionary_offset =
            u32::from_le_bytes(data[footer + 4..footer + 8].try_into().unwrap()) as usize;
        if tag_dictionary_offset > attribute_dictionary_offset
            || attribute_dictionary_offset > footer
        {
            return Err(malformed(format!(
                "dictionary offsets {tag_dictionary_offset}/{attribute_dictionary_offset} are invalid"
            )));
        }

        let (tag_names_raw, tag_dictionary, tag_end) = parse_modern_dictionary(
            data,
            tag_dictionary_offset,
            attribute_dictionary_offset,
            "tag",
            limits.max_dictionary_entries,
            version_number,
        )?;
        let dictionary_limit = if version == FileDbVersion::V3 {
            footer
                .checked_sub(8)
                .ok_or_else(|| malformed("v3 file has no room for its extra footer words".into()))?
        } else {
            footer
        };
        let v3_prefix = if version == FileDbVersion::V3 {
            Some([
                u32::from_le_bytes(
                    data[dictionary_limit..dictionary_limit + 4]
                        .try_into()
                        .unwrap(),
                ),
                u32::from_le_bytes(data[dictionary_limit + 4..footer].try_into().unwrap()),
            ])
        } else {
            None
        };
        let (attr_names_raw, attribute_dictionary, attr_end) = parse_modern_dictionary(
            data,
            attribute_dictionary_offset,
            dictionary_limit,
            "attribute",
            limits.max_dictionary_entries,
            version_number,
        )?;
        if tag_end != attribute_dictionary_offset || attr_end != dictionary_limit {
            return Err(malformed(format!(
                "dictionary padding does not end at the expected offsets ({tag_end}, {attr_end})"
            )));
        }

        let mut tag_names: BTreeMap<u16, String> = tag_names_raw.into_iter().collect();
        tag_names
            .entry(NONE_TAG_ID)
            .or_insert_with(|| "None".to_owned());
        let mut attribute_names: BTreeMap<u16, String> = attr_names_raw.into_iter().collect();
        attribute_names
            .entry(NONE_ATTRIBUTE_ID)
            .or_insert_with(|| "None".to_owned());

        let mut roots: Vec<FileDbNode> = Vec::new();
        let mut stack: Vec<FileDbTag> = Vec::new();
        let mut pos = 0usize;
        let content_end = tag_dictionary_offset;
        let mut node_count = 0usize;
        let mut tag_count = 0usize;
        let mut attribute_count = 0usize;
        loop {
            if content_end - pos < 8 {
                return Err(malformed(format!(
                    "node header at byte {pos} would cross into the dictionary section"
                )));
            }
            let size = u32::from_le_bytes(data[pos..pos + 4].try_into().unwrap()) as usize;
            let raw_id = u32::from_le_bytes(data[pos + 4..pos + 8].try_into().unwrap());
            pos += 8;
            if raw_id == 0 {
                if size != 0 {
                    return Err(malformed(format!(
                        "zero node id with non-zero size {size} at byte {}",
                        pos - 8
                    )));
                }
                if let Some(closed) = stack.pop() {
                    attach_node(&mut roots, &mut stack, FileDbNode::Tag(closed));
                    continue;
                }
                if data[pos..content_end].iter().any(|&byte| byte != 0) {
                    return Err(malformed(
                        "non-zero bytes after the final node terminator".into(),
                    ));
                }
                break;
            }
            if raw_id > u32::from(u16::MAX) {
                return Err(malformed(format!("node id {raw_id:#x} is outside u16")));
            }
            let id = raw_id as u16;
            let padded_size = size
                .checked_add(7)
                .map(|value| value & !7)
                .ok_or_else(|| malformed("node block size overflow".into()))?;
            if padded_size > content_end - pos {
                return Err(malformed(format!(
                    "node {id:#x} at byte {} crosses into the dictionary section",
                    pos - 8
                )));
            }
            node_count += 1;
            check_node_limit(node_count, limits.max_nodes)?;
            if id >= ATTRIBUTE_ID_BASE {
                if size > limits.max_attribute_bytes {
                    return Err(FileDbError::AttributeTooLarge {
                        offset: pos,
                        size,
                        limit: limits.max_attribute_bytes,
                    });
                }
                attribute_count += 1;
                let attribute = FileDbAttribute {
                    id,
                    name: attribute_names
                        .get(&id)
                        .cloned()
                        .unwrap_or_else(|| format!("a_{id}")),
                    value: data[pos..pos + size].to_vec(),
                };
                pos += padded_size;
                attach_node(&mut roots, &mut stack, FileDbNode::Attribute(attribute));
            } else {
                if stack.len() >= limits.max_depth {
                    return Err(FileDbError::TooDeep {
                        limit: limits.max_depth,
                    });
                }
                tag_count += 1;
                // Tag payload bytes (normally zero) are ignored by the
                // recovered reader; the 8-byte aligned block is skipped.
                pos += padded_size;
                stack.push(FileDbTag {
                    id,
                    name: tag_names
                        .get(&id)
                        .cloned()
                        .unwrap_or_else(|| format!("t_{id}")),
                    children: Vec::new(),
                });
            }
        }
        if let Some(unclosed) = stack.last() {
            let _ = unclosed;
            return Err(FileDbError::UnclosedTags { depth: stack.len() });
        }
        Ok(Self {
            version,
            file_size: data.len(),
            v3_prefix,
            tag_dictionary,
            attribute_dictionary,
            roots,
            node_count,
            tag_count,
            attribute_count,
        })
    }

    pub fn version(&self) -> FileDbVersion {
        self.version
    }

    pub fn file_size(&self) -> usize {
        self.file_size
    }

    pub fn roots(&self) -> &[FileDbNode] {
        &self.roots
    }

    pub fn root_tags(&self) -> impl Iterator<Item = &FileDbTag> {
        self.roots.iter().filter_map(FileDbNode::as_tag)
    }

    pub fn tag_dictionary(&self) -> &[FileDbNameId] {
        &self.tag_dictionary
    }

    pub fn attribute_dictionary(&self) -> &[FileDbNameId] {
        &self.attribute_dictionary
    }

    pub fn summary(&self) -> FileDbSummary {
        let root_tags: Vec<String> = self.root_tags().map(|tag| tag.name.clone()).collect();
        let top_level_tags = self
            .root_tags()
            .next()
            .map(|root| {
                root.child_tags()
                    .take(64)
                    .map(|tag| tag.name.clone())
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        FileDbSummary {
            version: self.version.number(),
            file_size: self.file_size,
            root_tags,
            top_level_tags,
            node_count: self.node_count,
            tag_count: self.tag_count,
            attribute_count: self.attribute_count,
            tag_dictionary_entries: self.tag_dictionary.len(),
            attribute_dictionary_entries: self.attribute_dictionary.len(),
        }
    }
}

fn parse_modern_dictionary(
    data: &[u8],
    start: usize,
    limit: usize,
    kind: &'static str,
    max_entries: usize,
    version: u8,
) -> Result<(Vec<NamePair>, Vec<FileDbNameId>, usize), FileDbError> {
    let malformed = |reason: String| FileDbError::MalformedModern { version, reason };
    if limit.saturating_sub(start) < 4 {
        return Err(FileDbError::Truncated {
            what: "modern dictionary count",
            offset: start,
        });
    }
    let count = u32::from_le_bytes(data[start..start + 4].try_into().unwrap()) as usize;
    if count > max_entries {
        return Err(FileDbError::TooManyDictionaryEntries {
            kind,
            count: count as u64,
            limit: max_entries,
        });
    }
    let ids_end = start
        .checked_add(4)
        .and_then(|value| value.checked_add(count.checked_mul(2)?))
        .ok_or_else(|| malformed("dictionary id table size overflow".into()))?;
    if ids_end > limit {
        return Err(malformed(format!(
            "{kind} dictionary id table crosses its section"
        )));
    }
    let ids: Vec<u16> = data[start + 4..ids_end]
        .chunks_exact(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .collect();
    let mut pos = ids_end;
    let mut name_pairs = Vec::with_capacity(count);
    let mut named = Vec::with_capacity(count);
    for &id in &ids {
        let Some(relative_end) = data[pos..limit].iter().position(|&byte| byte == 0) else {
            return Err(FileDbError::UnterminatedDictionaryName { kind, offset: pos });
        };
        let name = std::str::from_utf8(&data[pos..pos + relative_end])
            .map_err(|_| FileDbError::InvalidDictionaryUtf8 { kind, offset: pos })?
            .to_owned();
        pos += relative_end + 1;
        name_pairs.push((id, name.clone()));
        named.push(FileDbNameId { name, id });
    }
    let aligned = pos
        .checked_add(7)
        .map(|value| value & !7)
        .ok_or_else(|| malformed("dictionary alignment overflow".into()))?;
    if aligned > limit {
        return Err(malformed(format!(
            "{kind} dictionary alignment crosses its section"
        )));
    }
    if data[pos..aligned].iter().any(|&byte| byte != 0) {
        return Err(malformed(format!(
            "{kind} dictionary padding contains non-zero bytes"
        )));
    }
    Ok((name_pairs, named, aligned))
}

pub fn detect_version(data: &[u8]) -> FileDbVersion {
    if data.ends_with(&V2_MAGIC) {
        FileDbVersion::V2
    } else if data.ends_with(&V3_MAGIC) {
        FileDbVersion::V3
    } else {
        FileDbVersion::V1
    }
}

fn check_node_limit(count: usize, limit: usize) -> Result<(), FileDbError> {
    if count > limit {
        return Err(FileDbError::TooManyNodes {
            what: "FileDB",
            count,
            limit,
        });
    }
    Ok(())
}

fn attach_node(roots: &mut Vec<FileDbNode>, stack: &mut [FileDbTag], node: FileDbNode) {
    if let Some(parent) = stack.last_mut() {
        parent.children.push(node);
    } else {
        roots.push(node);
    }
}

type NamePair = (u16, String);

fn parse_dictionary(
    data: &[u8],
    cursor: &mut usize,
    end: usize,
    kind: &'static str,
    max_entries: usize,
) -> Result<(Vec<NamePair>, Vec<FileDbNameId>), FileDbError> {
    let start_cursor = *cursor;
    let (count, next) = read_7bit(data, *cursor, end)
        .map_err(|_| FileDbError::Invalid7BitInteger { offset: *cursor })?;
    *cursor = next;
    if count > max_entries as u64 {
        return Err(FileDbError::TooManyDictionaryEntries {
            kind,
            count,
            limit: max_entries,
        });
    }
    let count = count as usize;
    let mut name_pairs = Vec::with_capacity(count.min(4096));
    let mut ids = Vec::with_capacity(count.min(4096));
    for _ in 0..count {
        let name_start = *cursor;
        let Some(relative_end) = data[*cursor..end].iter().position(|&b| b == 0) else {
            return Err(FileDbError::UnterminatedDictionaryName {
                kind,
                offset: name_start,
            });
        };
        *cursor += relative_end + 1;
        let name = std::str::from_utf8(&data[name_start..name_start + relative_end])
            .map_err(|_| FileDbError::InvalidDictionaryUtf8 {
                kind,
                offset: name_start,
            })?
            .to_owned();
        if end - *cursor < 2 {
            return Err(FileDbError::Truncated {
                what: "dictionary id",
                offset: *cursor,
            });
        }
        let id = u16::from_le_bytes([data[*cursor], data[*cursor + 1]]);
        *cursor += 2;
        name_pairs.push((id, name.clone()));
        ids.push(FileDbNameId { name, id });
    }
    let _ = start_cursor;
    Ok((name_pairs, ids))
}

fn read_7bit(data: &[u8], mut pos: usize, end: usize) -> Result<(u64, usize), ()> {
    let start = pos;
    let mut result = 0u64;
    for index in 0..5 {
        if pos >= end {
            return Err(());
        }
        let byte = data[pos];
        pos += 1;
        result |= u64::from(byte & 0x7f) << (index * 7);
        if byte & 0x80 == 0 {
            return Ok((result, pos));
        }
    }
    let _ = start;
    Err(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_versions_from_trailer_and_defaults_to_v1() {
        assert_eq!(detect_version(b"anything"), FileDbVersion::V1);
        let mut v2 = b"x".to_vec();
        v2.extend_from_slice(&V2_MAGIC);
        assert_eq!(detect_version(&v2), FileDbVersion::V2);
        let mut v3 = b"x".to_vec();
        v3.extend_from_slice(&V3_MAGIC);
        assert_eq!(detect_version(&v3), FileDbVersion::V3);
    }

    #[test]
    fn rejects_short_inputs_without_panicking() {
        assert!(matches!(
            FileDbDocument::parse(&[0u8; 3]),
            Err(FileDbError::TooShort { .. })
        ));
        assert!(matches!(
            FileDbDocument::parse(&[0, 0, 0, 0, 0, 0, 0, 255]),
            Err(FileDbError::BadDictionaryOffset { .. })
        ));
    }
}
