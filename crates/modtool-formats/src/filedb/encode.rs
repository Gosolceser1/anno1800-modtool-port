//! Writes a FileDB document back.

use super::*;

impl FileDbDocument {
    /// Serialize this document as FileDB v1.
    ///
    /// Parsed documents retain their original IDs and dictionary order, so a
    /// parse → `to_v1_bytes` round-trip is byte-identical for all supplied
    /// v1 fixtures (including both small metadata files and full gamedata).
    /// Documents built programmatically will follow the same rules as the
    /// recovered format: tags use IDs below `0x8000`, attributes start at
    /// `0x8000`, and one root terminator follows the last root.
    pub fn to_v1_bytes(&self) -> Result<Vec<u8>, FileDbError> {
        if self.version != FileDbVersion::V1 {
            return Err(FileDbError::UnsupportedWriteVersion(self.version.number()));
        }
        let mut out = Vec::new();
        for node in &self.roots {
            write_node(node, &mut out)?;
        }
        out.extend_from_slice(&0u16.to_le_bytes());
        let tag_dictionary_offset =
            u32::try_from(out.len()).map_err(|_| FileDbError::InvalidDocument {
                reason: "content section is larger than the 32-bit v1 dictionary offset".into(),
            })?;
        write_dictionary(&self.tag_dictionary, &mut out)?;
        write_dictionary(&self.attribute_dictionary, &mut out)?;
        out.extend_from_slice(&tag_dictionary_offset.to_le_bytes());
        Ok(out)
    }

    /// Serialize using the document's own FileDB version (v1, v2 or v3).
    pub fn to_bytes(&self) -> Result<Vec<u8>, FileDbError> {
        match self.version {
            FileDbVersion::V1 => self.to_v1_bytes(),
            FileDbVersion::V2 | FileDbVersion::V3 => self.to_modern_bytes(self.version),
        }
    }

    /// Return the same in-memory tree tagged for another FileDB version.
    /// Newly selected v3 output gets the default two-u32 footer prefix; a
    /// parsed v3 document converted to v3 again keeps its original prefix.
    pub fn with_version(mut self, version: FileDbVersion) -> Self {
        self.version = version;
        if version != FileDbVersion::V3 {
            self.v3_prefix = None;
        }
        self
    }

    fn to_modern_bytes(&self, version: FileDbVersion) -> Result<Vec<u8>, FileDbError> {
        if self.version != version {
            return Err(FileDbError::UnsupportedWriteVersion(self.version.number()));
        }
        let mut out = Vec::new();
        for node in &self.roots {
            write_modern_node(node, &mut out)?;
        }
        out.extend_from_slice(&[0u8; 8]); // final root terminator
        let tag_dictionary_offset =
            u32::try_from(out.len()).map_err(|_| FileDbError::InvalidDocument {
                reason: "modern FileDB tag dictionary offset exceeds u32".into(),
            })?;
        write_modern_dictionary(&self.tag_dictionary, &mut out)?;
        let attribute_dictionary_offset =
            u32::try_from(out.len()).map_err(|_| FileDbError::InvalidDocument {
                reason: "modern FileDB attribute dictionary offset exceeds u32".into(),
            })?;
        write_modern_dictionary(&self.attribute_dictionary, &mut out)?;
        if version == FileDbVersion::V3 {
            let prefix = self.v3_prefix.unwrap_or([
                0,
                u32::try_from(self.node_count.saturating_add(1)).unwrap_or(u32::MAX),
            ]);
            out.extend_from_slice(&prefix[0].to_le_bytes());
            out.extend_from_slice(&prefix[1].to_le_bytes());
        }
        out.extend_from_slice(&tag_dictionary_offset.to_le_bytes());
        out.extend_from_slice(&attribute_dictionary_offset.to_le_bytes());
        out.extend_from_slice(match version {
            FileDbVersion::V2 => &V2_MAGIC,
            FileDbVersion::V3 => &V3_MAGIC,
            FileDbVersion::V1 => unreachable!("v1 has its own writer"),
        });
        Ok(out)
    }

    pub(crate) fn from_v1_parts(
        tag_dictionary: Vec<FileDbNameId>,
        attribute_dictionary: Vec<FileDbNameId>,
        roots: Vec<FileDbNode>,
        node_count: usize,
        tag_count: usize,
        attribute_count: usize,
    ) -> Self {
        Self {
            version: FileDbVersion::V1,
            file_size: 0,
            v3_prefix: None,
            tag_dictionary,
            attribute_dictionary,
            roots,
            node_count,
            tag_count,
            attribute_count,
        }
    }
}

pub(super) fn write_node(node: &FileDbNode, out: &mut Vec<u8>) -> Result<(), FileDbError> {
    match node {
        FileDbNode::Tag(tag) => {
            if tag.id == 0 || tag.id >= ATTRIBUTE_ID_BASE {
                return Err(FileDbError::InvalidDocument {
                    reason: format!("tag {:?} has invalid id {:#x}", tag.name, tag.id),
                });
            }
            out.extend_from_slice(&tag.id.to_le_bytes());
            for child in &tag.children {
                write_node(child, out)?;
            }
            out.extend_from_slice(&0u16.to_le_bytes());
        }
        FileDbNode::Attribute(attribute) => {
            if attribute.id < ATTRIBUTE_ID_BASE {
                return Err(FileDbError::InvalidDocument {
                    reason: format!(
                        "attribute {:?} has invalid id {:#x}",
                        attribute.name, attribute.id
                    ),
                });
            }
            let length =
                u32::try_from(attribute.value.len()).map_err(|_| FileDbError::InvalidDocument {
                    reason: format!("attribute {:?} is too large for v1", attribute.name),
                })?;
            out.extend_from_slice(&attribute.id.to_le_bytes());
            write_7bit(out, length);
            out.extend_from_slice(&attribute.value);
        }
    }
    Ok(())
}

pub(super) fn write_dictionary(
    entries: &[FileDbNameId],
    out: &mut Vec<u8>,
) -> Result<(), FileDbError> {
    let count = u32::try_from(entries.len()).map_err(|_| FileDbError::InvalidDocument {
        reason: "dictionary has too many entries".into(),
    })?;
    write_7bit(out, count);
    for entry in entries {
        if entry.name.as_bytes().contains(&0) {
            return Err(FileDbError::InvalidDocument {
                reason: format!("dictionary name contains NUL: {:?}", entry.name),
            });
        }
        out.extend_from_slice(entry.name.as_bytes());
        out.push(0);
        out.extend_from_slice(&entry.id.to_le_bytes());
    }
    Ok(())
}

pub(super) fn write_7bit(out: &mut Vec<u8>, mut value: u32) {
    while value >= 0x80 {
        out.push((value as u8 & 0x7f) | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
}

pub(super) fn write_modern_node(node: &FileDbNode, out: &mut Vec<u8>) -> Result<(), FileDbError> {
    match node {
        FileDbNode::Tag(tag) => {
            if tag.id == 0 || tag.id >= ATTRIBUTE_ID_BASE {
                return Err(FileDbError::InvalidDocument {
                    reason: format!("tag {:?} has invalid id {:#x}", tag.name, tag.id),
                });
            }
            out.extend_from_slice(&0u32.to_le_bytes()); // tag payload size
            out.extend_from_slice(&u32::from(tag.id).to_le_bytes());
            for child in &tag.children {
                write_modern_node(child, out)?;
            }
            out.extend_from_slice(&[0u8; 8]);
        }
        FileDbNode::Attribute(attribute) => {
            if attribute.id < ATTRIBUTE_ID_BASE {
                return Err(FileDbError::InvalidDocument {
                    reason: format!(
                        "attribute {:?} has invalid id {:#x}",
                        attribute.name, attribute.id
                    ),
                });
            }
            let size =
                u32::try_from(attribute.value.len()).map_err(|_| FileDbError::InvalidDocument {
                    reason: format!("attribute {:?} does not fit a v2/v3 record", attribute.name),
                })?;
            out.extend_from_slice(&size.to_le_bytes());
            out.extend_from_slice(&u32::from(attribute.id).to_le_bytes());
            out.extend_from_slice(&attribute.value);
            let padding = (8 - (attribute.value.len() % 8)) % 8;
            out.extend(std::iter::repeat_n(0u8, padding));
        }
    }
    Ok(())
}

pub(super) fn write_modern_dictionary(
    entries: &[FileDbNameId],
    out: &mut Vec<u8>,
) -> Result<(), FileDbError> {
    let count = u32::try_from(entries.len()).map_err(|_| FileDbError::InvalidDocument {
        reason: "modern dictionary has too many entries".into(),
    })?;
    out.extend_from_slice(&count.to_le_bytes());
    for entry in entries {
        out.extend_from_slice(&entry.id.to_le_bytes());
    }
    for entry in entries {
        if entry.name.as_bytes().contains(&0) {
            return Err(FileDbError::InvalidDocument {
                reason: format!("dictionary name contains NUL: {:?}", entry.name),
            });
        }
        out.extend_from_slice(entry.name.as_bytes());
        out.push(0);
    }
    while out.len() % 8 != 0 {
        out.push(0);
    }
    Ok(())
}
