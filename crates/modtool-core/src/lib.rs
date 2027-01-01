//! Core data contracts shared by the ModTool Rust revival.
//!
//! This crate is deliberately free of GUI, archive and filesystem-layout
//! assumptions. The shipping contracts are the extraction manifest, a
//! portable conservative archive-relative path type, and a tolerant,
//! lossless-enough DOM for Anno asset XML ([`asset_xml`]).

pub mod asset_xml;
pub mod autoit;
pub mod files;
pub mod game_text;
pub mod hash;
pub mod manifest;
pub mod modop_type;
pub mod parse;
pub mod path;
pub mod xml;

pub use asset_xml::{
    Attribute, Diagnostic, DiagnosticKind, Document, DocumentStats, Encoding, EncodingPolicy,
    NodeId, NodeKind, ParseLimits, ParseMode, ParseOptions, XmlError,
};
pub use manifest::{
    EntryFlags, ExtractionManifest, FormatIdentity, MANIFEST_SCHEMA_VERSION, ManifestEntry,
    ManifestSummary, SourceIdentity, ToolInfo,
};
pub use modop_type::{
    ADD, ADD_NEXT_SIBLING, ADD_PREV_SIBLING, ALL as MODOP_TYPES, MERGE, REMOVE, REPLACE,
    canonical as canonical_modop_type, is_canonical as is_canonical_modop_type,
    is_type as is_modop_type, with_canonical_types as with_canonical_modop_types,
};
pub use path::{SafePathError, SafeRelativePath};
