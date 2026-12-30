use serde::{Deserialize, Serialize};

pub const MANIFEST_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolInfo {
    pub name: String,
    pub version: String,
}

impl ToolInfo {
    pub fn modtool() -> Self {
        Self {
            name: "modtool".to_owned(),
            version: env!("CARGO_PKG_VERSION").to_owned(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceIdentity {
    /// Basename only. Absolute local paths are deliberately not recorded.
    pub name: String,
    pub size_bytes: u64,
    /// Lower-case SHA-256 of the complete input file.
    pub sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FormatIdentity {
    pub kind: String,
    pub version: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct EntryFlags {
    pub compressed: bool,
    pub encrypted: bool,
    pub memory_resident: bool,
    pub deleted: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManifestEntry {
    /// Normalized archive-relative path using `/` separators.
    pub path: String,
    pub size_bytes: u64,
    pub sha256: String,
    /// Number of bytes occupied by the entry in its archive.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stored_size_bytes: Option<u64>,
    /// Archive-relative or memory-resident payload-relative offset.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data_offset: Option<u64>,
    /// Raw timestamp field from the container, not a proof of a valid date.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timestamp_unix: Option<u64>,
    pub flags: EntryFlags,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManifestSummary {
    pub entry_count: usize,
    pub total_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExtractionManifest {
    pub schema_version: u32,
    pub tool: ToolInfo,
    pub source: SourceIdentity,
    pub format: FormatIdentity,
    pub summary: ManifestSummary,
    pub entries: Vec<ManifestEntry>,
}

impl ExtractionManifest {
    pub fn new(
        source: SourceIdentity,
        format: FormatIdentity,
        entries: Vec<ManifestEntry>,
    ) -> Self {
        let summary = ManifestSummary {
            entry_count: entries.len(),
            total_bytes: entries.iter().map(|e| e.size_bytes).sum(),
        };
        Self {
            schema_version: MANIFEST_SCHEMA_VERSION,
            tool: ToolInfo::modtool(),
            source,
            format,
            summary,
            entries,
        }
    }

    /// Deterministic, human-readable JSON for an extraction receipt.
    pub fn to_json_pretty(&self) -> Result<String, serde_json::Error> {
        let mut text = serde_json::to_string_pretty(self)?;
        text.push('\n');
        Ok(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summary_is_derived_from_entries() {
        let manifest = ExtractionManifest::new(
            SourceIdentity {
                name: "example.a7t".into(),
                size_bytes: 10,
                sha256: "00".repeat(32),
            },
            FormatIdentity {
                kind: "rda".into(),
                version: "2.2".into(),
            },
            vec![ManifestEntry {
                path: "data/file.bin".into(),
                size_bytes: 42,
                sha256: "11".repeat(32),
                stored_size_bytes: Some(21),
                data_offset: Some(792),
                timestamp_unix: None,
                flags: EntryFlags {
                    compressed: true,
                    ..EntryFlags::default()
                },
            }],
        );
        assert_eq!(manifest.summary.entry_count, 1);
        assert_eq!(manifest.summary.total_bytes, 42);
        let json = manifest.to_json_pretty().unwrap();
        assert!(json.ends_with('\n'));
        assert!(json.contains("\"schema_version\": 1"));
        // Timestamp 0 is omitted rather than invented as a date.
        assert!(!json.contains("timestamp_unix"));
    }
}
