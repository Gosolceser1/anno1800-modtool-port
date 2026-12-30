//! Versions, limits, errors and nodes of a FileDB document.

use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum FileDbVersion {
    V1,
    V2,
    V3,
}

impl FileDbVersion {
    pub fn number(self) -> u8 {
        match self {
            Self::V1 => 1,
            Self::V2 => 2,
            Self::V3 => 3,
        }
    }

    pub fn from_number(number: u8) -> Option<Self> {
        match number {
            1 => Some(Self::V1),
            2 => Some(Self::V2),
            3 => Some(Self::V3),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct FileDbLimits {
    pub max_nodes: usize,
    pub max_depth: usize,
    pub max_attribute_bytes: usize,
    pub max_dictionary_entries: usize,
}

impl Default for FileDbLimits {
    fn default() -> Self {
        Self {
            max_nodes: 3_000_000,
            max_depth: 256,
            max_attribute_bytes: 512 * 1024 * 1024,
            max_dictionary_entries: 1_000_000,
        }
    }
}

#[derive(Debug, Error)]
pub enum FileDbError {
    #[error("not a FileDB document: only {actual} bytes")]
    TooShort { actual: usize },
    #[error(
        "unsupported FileDB version {0}; this build implements the fixture-validated v1 reader only"
    )]
    UnsupportedVersion(u8),
    #[error("truncated FileDB while reading {what} at byte {offset}")]
    Truncated { what: &'static str, offset: usize },
    #[error("FileDB dictionary offset {offset} is beyond the dictionary section end {end}")]
    BadDictionaryOffset { offset: usize, end: usize },
    #[error("FileDB dictionary {kind} entry count {count} exceeds limit {limit}")]
    TooManyDictionaryEntries {
        kind: &'static str,
        count: u64,
        limit: usize,
    },
    #[error("unterminated FileDB dictionary {kind} name at byte {offset}")]
    UnterminatedDictionaryName { kind: &'static str, offset: usize },
    #[error("invalid UTF-8 in FileDB dictionary {kind} name at byte {offset}")]
    InvalidDictionaryUtf8 { kind: &'static str, offset: usize },
    #[error("invalid 7-bit encoded integer at byte {offset}")]
    Invalid7BitInteger { offset: usize },
    #[error(
        "FileDB dictionary parsing ended at {actual}, expected {expected} (before the 4-byte footer)"
    )]
    DictionaryLength { actual: usize, expected: usize },
    #[error("FileDB {what} node count {count} exceeds limit {limit}")]
    TooManyNodes {
        what: &'static str,
        count: usize,
        limit: usize,
    },
    #[error("FileDB nesting exceeds limit {limit}")]
    TooDeep { limit: usize },
    #[error("FileDB attribute at byte {offset} declares {size} bytes, over the limit {limit}")]
    AttributeTooLarge {
        offset: usize,
        size: usize,
        limit: usize,
    },
    #[error("FileDB has unclosed tags at end of content (depth {depth})")]
    UnclosedTags { depth: usize },
    #[error("non-zero bytes follow the final FileDB root terminator at byte {offset}")]
    TrailingBytes { offset: usize },
    #[error("invalid FileDB document for serialization: {reason}")]
    InvalidDocument { reason: String },
    #[error("cannot write FileDB version {0} with the v1 writer")]
    UnsupportedWriteVersion(u8),
    #[error("FileDB raw XML error: {reason}")]
    Xml { reason: String },
    #[error("malformed FileDB v{version} document: {reason}")]
    MalformedModern { version: u8, reason: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FileDbNameId {
    pub name: String,
    pub id: u16,
}

#[derive(Debug, Clone)]
pub struct FileDbTag {
    pub id: u16,
    pub name: String,
    pub children: Vec<FileDbNode>,
}

impl FileDbTag {
    pub fn child_tags(&self) -> impl Iterator<Item = &FileDbTag> {
        self.children.iter().filter_map(FileDbNode::as_tag)
    }

    pub fn child_tag(&self, name: &str) -> Option<&FileDbTag> {
        self.child_tags().find(|child| child.name == name)
    }

    pub fn child_attributes(&self) -> impl Iterator<Item = &FileDbAttribute> {
        self.children.iter().filter_map(FileDbNode::as_attribute)
    }

    pub fn child_attribute(&self, name: &str) -> Option<&[u8]> {
        self.child_attributes()
            .find(|attribute| attribute.name == name)
            .map(|attribute| attribute.value.as_slice())
    }
}

#[derive(Debug, Clone)]
pub struct FileDbAttribute {
    pub id: u16,
    pub name: String,
    pub value: Vec<u8>,
}

#[derive(Debug, Clone)]
pub enum FileDbNode {
    Tag(FileDbTag),
    Attribute(FileDbAttribute),
}

impl FileDbNode {
    pub fn as_tag(&self) -> Option<&FileDbTag> {
        match self {
            Self::Tag(tag) => Some(tag),
            Self::Attribute(_) => None,
        }
    }

    pub fn as_attribute(&self) -> Option<&FileDbAttribute> {
        match self {
            Self::Attribute(attribute) => Some(attribute),
            Self::Tag(_) => None,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct FileDbSummary {
    pub version: u8,
    pub file_size: usize,
    pub root_tags: Vec<String>,
    pub top_level_tags: Vec<String>,
    pub node_count: usize,
    pub tag_count: usize,
    pub attribute_count: usize,
    pub tag_dictionary_entries: usize,
    pub attribute_dictionary_entries: usize,
}
