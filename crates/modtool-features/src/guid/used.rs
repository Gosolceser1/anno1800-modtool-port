//! "The list of the numbers in use."

use modtool_core::xml::read_xml_document;

use super::*;

/// `guids.cache`: one decimal GUID per line, written by `CreateCache.exe`
/// (`File.WriteAllLines("..\Temp\guids.cache", guidsCache)`) and read by
/// `GETUSEDGUIDSFROMCACHE` (57416-57428).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GuidCache {
    guids: BTreeSet<u32>,
}

impl GuidCache {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn len(&self) -> usize {
        self.guids.len()
    }

    pub fn is_empty(&self) -> bool {
        self.guids.is_empty()
    }

    pub fn contains(&self, guid: u32) -> bool {
        self.guids.contains(&guid)
    }

    pub fn iter(&self) -> impl Iterator<Item = u32> + '_ {
        self.guids.iter().copied()
    }

    /// Insert a GUID; returns `true` when it was new. IDs outside the positive
    /// 32-bit range are ignored.
    pub fn insert(&mut self, guid: u32) -> bool {
        guid != 0 && self.guids.insert(guid)
    }

    /// Parse cache text. Invalid and blank lines are skipped and counted.
    pub fn parse(text: &str) -> (Self, usize) {
        let mut cache = Self::new();
        let mut skipped = 0usize;
        for line in text.lines() {
            let line = line.trim().trim_start_matches('\u{feff}');
            if line.is_empty() {
                continue;
            }
            match modtool_core::parse::parse_decimal_u32(line) {
                Some(value) if value != 0 => {
                    if !cache.insert(value) {
                        skipped += 1;
                    }
                }
                _ => skipped += 1,
            }
        }
        (cache, skipped)
    }

    /// Parse cache bytes as written by `CreateCache` (auto-detects UTF-8 BOM).
    pub fn from_text(text: &str) -> Self {
        Self::parse(text).0
    }

    /// Serialize sorted, one GUID per line, CRLF like `File.WriteAllLines`.
    pub fn to_text(&self) -> String {
        let mut out = String::new();
        for guid in &self.guids {
            out.push_str(&guid.to_string());
            out.push_str("\r\n");
        }
        out
    }

    /// Load a cache file. `Ok(None)` when the file does not exist.
    pub fn load(path: &Path) -> Result<Option<(Self, usize)>, GuidManagerError> {
        if !path.is_file() {
            return Ok(None);
        }
        let bytes = fs::read(path).map_err(|source| GuidManagerError::Io {
            path: path.to_path_buf(),
            source,
        })?;
        let text = String::from_utf8_lossy(&bytes);
        Ok(Some(Self::parse(&text)))
    }

    /// Write the cache atomically (LF or CRLF is normalised to CRLF).
    pub fn save(&self, path: &Path) -> Result<(), GuidManagerError> {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent).map_err(|source| GuidManagerError::Io {
                path: parent.to_path_buf(),
                source,
            })?;
        }
        atomic_write(path, self.to_text().as_bytes()).map_err(|source| GuidManagerError::Io {
            path: path.to_path_buf(),
            source,
        })
    }

    /// Build a fresh registry seeded with every cached GUID.
    pub fn to_registry(&self) -> GuidRegistry {
        let mut registry = GuidRegistry::with_legacy_reservations();
        for guid in &self.guids {
            registry.insert(Guid::new(*guid), "guids.cache");
        }
        registry
    }
}

/// Where the used-GUID list came from (`GETUSEDGUIDSFROMCACHE` fallback).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UsedGuidsSource {
    /// `guids.cache` existed and contributed at least one GUID.
    Cache,
    /// No usable cache; the hard-coded reservations (and Docklands texts) were
    /// used, like `GETUSEDGUIDS`.
    Seeded,
}

/// Result of [`load_used_guids`].
#[derive(Debug, Clone)]
pub struct UsedGuidsReport {
    pub source: UsedGuidsSource,
    pub registry: GuidRegistry,
    /// Number of valid GUIDs loaded from `guids.cache`.
    pub cache_entries: usize,
    /// Number of hard-coded reservation GUIDs (`GETUSEDGUIDS`).
    pub reserved: usize,
    /// Number of GUIDs added from the Docklands text file.
    pub docklands_guids: usize,
    /// Invalid cache lines skipped.
    pub skipped_cache_lines: usize,
}

/// `GETUSEDGUIDSFROMCACHE` (57416-57428) + `GETUSEDGUIDS` (57429-57458) +
/// `ADDUSEDGUID`.
///
/// Unlike the original, the hard-coded reserved GUIDs and the Docklands text
/// GUIDs are always added, even when a cache exists (the original replaced the
/// whole list with the cache contents and could hand out reserved IDs after a
/// cache hit).
pub fn load_used_guids(
    cache_path: &Path,
    docklands_texts: Option<&Path>,
    base: u32,
) -> UsedGuidsReport {
    let mut registry = GuidRegistry::with_range(base, u32::MAX);
    let reserved = registry.reserve_legacy_builtin_guids();
    let docklands_guids = match docklands_texts {
        Some(path) => add_guids_from_texts_file(&mut registry, path, base).unwrap_or(0),
        None => 0,
    };
    let mut report = UsedGuidsReport {
        source: UsedGuidsSource::Seeded,
        registry,
        cache_entries: 0,
        reserved,
        docklands_guids,
        skipped_cache_lines: 0,
    };
    if let Ok(Some((cache, skipped))) = GuidCache::load(cache_path) {
        report.skipped_cache_lines = skipped;
        if !cache.is_empty() {
            for guid in cache.iter() {
                report.registry.insert(Guid::new(guid), "guids.cache");
            }
            report.cache_entries = cache.len();
            report.source = UsedGuidsSource::Cache;
        }
    }
    report
}

/// Add GUIDs from a localized texts file (`Docklands\data\config\gui\texts_*.xml`)
/// exactly like the tail of `GETUSEDGUIDS` (57449-57458): every
/// `//Text/GUID` value at or above `min`.
pub fn add_guids_from_texts_file(
    registry: &mut GuidRegistry,
    path: &Path,
    min: u32,
) -> Result<usize, GuidManagerError> {
    let doc = read_xml_document(path)?;
    let mut added = 0usize;
    let guids = text_guids(&doc);
    for value in guids {
        if value >= min && registry.insert(Guid::new(value), path.display().to_string()) {
            added += 1;
        }
    }
    Ok(added)
}

fn text_guids(doc: &Document) -> Vec<u32> {
    let mut out = Vec::new();
    let root = doc.root();
    for node in doc.descendants_named(root, "GUID") {
        let parent_name = doc
            .parent(node)
            .and_then(|parent| doc.name(parent))
            .unwrap_or("");
        if parent_name != "Text" {
            continue;
        }
        if let Some(text) = doc.text_content(node)
            && let Some(value) = modtool_core::parse::parse_decimal_u32(text.trim())
        {
            out.push(value);
        }
    }
    out
}
