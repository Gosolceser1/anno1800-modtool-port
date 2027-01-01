//! Helpers for files and XML text.

use super::*;

pub(super) static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

pub(super) fn temp_sibling(path: &Path, tag: &str) -> PathBuf {
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let counter = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let stem = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("file");
    parent.join(format!(".{stem}.{tag}.{}.{counter}", std::process::id()))
}

/// Write `bytes` to `path` atomically (temp file in the same directory, then
/// rename over the destination).  Parent directories are created.
pub(super) fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), ExportError> {
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent).map_err(|source| io_error(parent, source))?;
    let temp = temp_sibling(path, "tmp");
    fs::write(&temp, bytes).map_err(|source| {
        let _ = fs::remove_file(&temp);
        io_error(&temp, source)
    })?;
    if let Err(source) = fs::rename(&temp, path) {
        let _ = fs::remove_file(&temp);
        return Err(io_error(path, source));
    }
    Ok(())
}

pub(super) fn read_bytes(path: &Path) -> Result<Vec<u8>, ExportError> {
    fs::read(path).map_err(|source| {
        if source.kind() == std::io::ErrorKind::NotFound {
            ExportError::MissingInput(path.to_path_buf())
        } else {
            io_error(path, source)
        }
    })
}

pub(super) fn safe_relative(raw: &str, what: &str) -> Result<SafeRelativePath, ExportError> {
    SafeRelativePath::parse(raw).map_err(|source| ExportError::UnsafePath {
        path: what.to_owned(),
        reason: source.to_string(),
    })
}

/// AutoIt `Int()`-like normalization for GUID comparison: trim, decimal digits
/// lose leading zeros, anything else is returned trimmed.
pub(super) fn normalize_guid_text(raw: &str) -> String {
    buildmenu::normalize_guid(raw)
}

/// Rewrite the XML declaration's `encoding` pseudo-attribute to `utf-8` so a
/// UTF-8 document serialized by `Document::to_string()` is self-consistent.
/// A declaration without `encoding` (or without a declaration at all) is left
/// untouched.
pub(super) fn normalize_xml_declaration_utf8(xml: &str) -> String {
    let Some(start) = xml.find("<?xml") else {
        return xml.to_owned();
    };
    let Some(relative_end) = xml[start..].find("?>") else {
        return xml.to_owned();
    };
    let end = start + relative_end + 2;
    let declaration = &xml[start..end];
    let lower = declaration.to_ascii_lowercase();
    let Some(encoding_at) = lower.find("encoding") else {
        return xml.to_owned();
    };
    let after = &declaration[encoding_at + "encoding".len()..];
    let Some(quote_offset) = after.find(['"', '\'']) else {
        return xml.to_owned();
    };
    let quote = after.as_bytes()[quote_offset] as char;
    let value_start = encoding_at + "encoding".len() + quote_offset + 1;
    let Some(value_len) = declaration[value_start..].find(quote) else {
        return xml.to_owned();
    };
    let value = &declaration[value_start..value_start + value_len];
    if value.eq_ignore_ascii_case("utf-8") || value.eq_ignore_ascii_case("utf8") {
        return xml.to_owned();
    }
    let mut output = String::with_capacity(xml.len() + 4);
    output.push_str(&xml[..value_start]);
    output.push_str("utf-8");
    output.push_str(&xml[value_start + value_len..]);
    output
}

/// Sanitize text for an XML 1.0 comment (`--` and a trailing `-` are illegal).
pub(super) fn comment_text(raw: &str) -> String {
    let mut text = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '\t' | '\n' | '\r' => text.push(' '),
            '\u{0}'..='\u{1F}' | '\u{7F}' | '\u{FFFE}' | '\u{FFFF}' => {}
            _ => text.push(ch),
        }
    }
    while text.contains("--") {
        text = text.replace("--", "- -");
    }
    while text.ends_with('-') {
        text.push(' ');
    }
    text
}

/// Return the text of the first direct child element named `name`.
pub(super) fn child_text(document: &Document, parent: NodeId, name: &str) -> Option<String> {
    document
        .child(parent, name)
        .and_then(|node| document.text_content(node))
        .map(|text| text.trim().to_owned())
}

/// Collect `Asset/Values/Standard/GUID` values in document order.
pub(super) fn asset_guids_in_document(document: &Document) -> Vec<String> {
    let mut guids = Vec::new();
    for asset in document.descendants_named(document.root(), "Asset") {
        if let Some(text) = document.path_text(asset, &["Values", "Standard", "GUID"]) {
            let value = text.trim();
            if !value.is_empty() {
                guids.push(value.to_owned());
            }
        }
    }
    guids
}

/// Collect every `Standard/GUID` descendant (the original `//Standard/GUID`
/// XPath), in document order.
pub fn standard_guids_in_document(document: &Document) -> Vec<String> {
    let mut guids = Vec::new();
    for standard in document.descendants_named(document.root(), "Standard") {
        for guid in document.children_named(standard, "GUID") {
            if let Some(text) = document.text_content(guid) {
                let value = text.trim();
                if !value.is_empty() {
                    guids.push(value.to_owned());
                }
            }
        }
    }
    guids
}

/// Copy all files below `source` into `destination` (recursively, sorted).
/// Symlinks and reparse points are skipped with a warning; unsafe relative
/// names abort the copy.
pub(super) fn copy_directory_tree(
    source: &Path,
    destination: &Path,
    warnings: &mut Vec<String>,
) -> Result<usize, ExportError> {
    let mut pending = vec![(source.to_path_buf(), PathBuf::new())];
    let mut copied = 0usize;
    while let Some((dir, relative)) = pending.pop() {
        let mut entries: Vec<_> = fs::read_dir(&dir)
            .map_err(|error| io_error(&dir, error))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| io_error(&dir, error))?;
        entries.sort_by_cached_key(|entry| {
            modtool_core::files::windows_order_key(&entry.file_name().to_string_lossy())
        });
        for entry in entries {
            let name = entry.file_name().to_string_lossy().into_owned();
            let child_relative = if relative.as_os_str().is_empty() {
                PathBuf::from(&name)
            } else {
                relative.join(&name)
            };
            let relative_slash = child_relative.to_string_lossy().replace('\\', "/");
            let _safe = safe_relative(&relative_slash, &relative_slash)?;
            let file_type = entry
                .file_type()
                .map_err(|error| io_error(&entry.path(), error))?;
            if file_type.is_symlink() {
                warnings.push(format!(
                    "skipped symbolic link in model folder: {}",
                    entry.path().display()
                ));
                continue;
            }
            if file_type.is_dir() {
                pending.push((entry.path(), child_relative));
            } else if file_type.is_file() {
                let target = destination.join(&child_relative);
                write_atomic(&target, &read_bytes(&entry.path())?)?;
                copied += 1;
            }
        }
    }
    Ok(copied)
}

/// Copy one [`ExtraResource`] into the staged mod folder and return the
/// mod-relative paths written (sorted).
pub(super) fn copy_extra_resource(
    stage: &Path,
    resource: &ExtraResource,
    warnings: &mut Vec<String>,
) -> Result<Vec<String>, ExportError> {
    validate_extra_resource(resource)?;
    match resource {
        ExtraResource::File {
            source,
            relative_path,
        } => {
            let relative = safe_relative(relative_path, relative_path)?;
            let relative_slash = relative.as_slash_string();
            write_atomic(&stage.join(relative.as_path()), &read_bytes(source)?)?;
            Ok(vec![relative_slash])
        }
        ExtraResource::Directory {
            source,
            relative_path,
        } => {
            let relative = safe_relative(relative_path, relative_path)?;
            let destination = stage.join(relative.as_path());
            fs::create_dir_all(&destination).map_err(|error| io_error(&destination, error))?;
            let before = list_mod_files(stage)?;
            copy_directory_tree(source, &destination, warnings)?;
            let prefix = format!("{}/", relative.as_slash_string());
            let after = list_mod_files(stage)?;
            Ok(after
                .into_iter()
                .filter(|file| !before.contains(file) && file.starts_with(&prefix))
                .collect())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copy_directory_tree_visits_entries_in_windows_order() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("source");
        let destination = dir.path().join("destination");
        fs::create_dir_all(&source).unwrap();
        fs::create_dir_all(&destination).unwrap();
        for name in ["-m", "1", "a", "B1", "b10", "b9", "k", "_u"] {
            fs::write(source.join(name), b"x").unwrap();
        }
        // Existing directories make write_atomic fail at the first of these
        // two names in traversal order.
        fs::create_dir_all(destination.join("a")).unwrap();
        fs::create_dir_all(destination.join("B1")).unwrap();
        let mut warnings = Vec::new();
        match copy_directory_tree(&source, &destination, &mut warnings) {
            Err(ExportError::Io { path, .. }) => assert_eq!(path, destination.join("a")),
            other => panic!("expected an I/O error at the first conflicting name, got {other:?}"),
        }
    }
}
