//! Helpers for parsing and writing files.

use super::*;

/// Lenient numeric GUID text to [`Guid`]: surrounding whitespace and leading
/// zeros are accepted and canonicalized; signs are rejected. Empty/invalid
/// text returns `None`.
pub(super) fn parse_guid_text(raw: &str) -> Option<Guid> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.starts_with('+') {
        return None;
    }
    trimmed.parse::<u32>().ok().map(Guid::new)
}

/// Lenient numeric amount text to `u32` (trimmed; signs rejected).
pub(super) fn parse_u32_text(raw: &str) -> Option<u32> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.starts_with('+') {
        return None;
    }
    trimmed.parse::<u32>().ok()
}

/// Parse UTF-8 text while ignoring a legacy `encoding="…"` declaration (the
/// bytes are already Unicode) and require MSXML-level well-formedness.
pub(super) fn parse_utf8_document(xml: &str, source: &str) -> Result<Document, TriggerError> {
    let xml = xml.strip_prefix('\u{feff}').unwrap_or(xml);
    let options = ParseOptions::tolerant()
        .with_encoding(EncodingPolicy::Force(Encoding::Utf8 { bom: false }));
    let document = Document::parse_bytes_with(xml.as_bytes(), &options).map_err(|error| {
        TriggerError::Xml {
            context: source.to_owned(),
            error,
        }
    })?;
    ensure_well_formed(document, source)
}

/// Parse raw bytes with detected encoding and require well-formedness.
pub(super) fn parse_well_formed_bytes(
    bytes: &[u8],
    source: &str,
) -> Result<Document, TriggerError> {
    let document = Document::parse_bytes(bytes).map_err(|error| TriggerError::Xml {
        context: source.to_owned(),
        error,
    })?;
    ensure_well_formed(document, source)
}

pub(super) fn ensure_well_formed(
    document: Document,
    source: &str,
) -> Result<Document, TriggerError> {
    if document.is_well_formed() {
        Ok(document)
    } else {
        let detail = document
            .diagnostics()
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("; ");
        Err(TriggerError::MalformedXml {
            context: source.to_owned(),
            detail,
        })
    }
}

/// First root element name for the reset implementation; anything other than
/// `<ModOps>` is [`TriggerError::UnsupportedRoot`].
pub(super) fn modops_root(document: &Document) -> Result<String, TriggerError> {
    let Some(root) = document.root_element() else {
        return Err(TriggerError::UnsupportedRoot {
            found: "(none)".to_owned(),
        });
    };
    let name = document.name(root).unwrap_or("").to_owned();
    if name == "ModOps" {
        Ok(name)
    } else {
        Err(TriggerError::UnsupportedRoot { found: name })
    }
}

pub(super) static NEXT_TEMP_FILE: AtomicU64 = AtomicU64::new(0);

/// Write `bytes` to `path` atomically: create parent directories, write and
/// fsync a temporary sibling, then rename it over the target. The target's
/// existing directory check prevents replacing a directory; a symlink target
/// is replaced as a link, never followed.
pub(super) fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), TriggerError> {
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent).map_err(|source| TriggerError::Write {
        path: path.to_path_buf(),
        source,
    })?;
    if let Ok(metadata) = fs::symlink_metadata(path)
        && metadata.is_dir()
    {
        return Err(TriggerError::Write {
            path: path.to_path_buf(),
            source: std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "output path is a directory",
            ),
        });
    }
    let file_stem = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "triggers".to_owned());
    let (temporary, mut file) = loop {
        let sequence = NEXT_TEMP_FILE.fetch_add(1, Ordering::Relaxed);
        let temporary = parent.join(format!(
            ".{file_stem}.{}.{}.tmp",
            std::process::id(),
            sequence
        ));
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)
        {
            Ok(file) => break (temporary, file),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(source) => {
                return Err(TriggerError::Write {
                    path: path.to_path_buf(),
                    source,
                });
            }
        }
    };
    let result = (|| -> std::io::Result<()> {
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temporary, path)
    })();
    if let Err(source) = result {
        let _ = fs::remove_file(&temporary);
        return Err(TriggerError::Write {
            path: path.to_path_buf(),
            source,
        });
    }
    Ok(())
}
