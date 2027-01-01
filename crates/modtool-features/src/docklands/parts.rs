//! Times, files and XML steps used by all of Docklands.

use modtool_tools::beautify::beautify_modops;

use super::*;

/// First descendant named `name` under the ModOps root of `path`.
pub(super) fn required_descendant(
    document: &Document,
    path: &Path,
    name: &str,
) -> Result<NodeId, DocklandsError> {
    let root = modops_root(document, path)?;
    document
        .descendants_named(root, name)
        .next()
        .ok_or_else(|| DocklandsError::MissingNode {
            element: name.to_owned(),
            context: path.display().to_string(),
        })
}

/// `MINTOSEC` (69376): minutes and seconds may be separated by any of
/// `: . - , ;` or a blank, a single number means minutes. 0 when there is no
/// number.
pub fn min_to_sec(input: &str) -> u64 {
    let mut parts = input
        .split([':', '.', ' ', '-', ',', ';'])
        .map(|part| crate::editors::autoit_int(part).max(0) as u64);
    let minutes = parts.next().unwrap_or(0);
    let seconds = parts.next().unwrap_or(0);
    minutes.saturating_mul(60).saturating_add(seconds)
}

/// `SECTOMIN($VAL[1] / 1000)` for the millisecond `TraderTransferTime`
/// (`UPDATEDOCKLANDS` 69752).
///
/// The legacy division is a floating-point division followed by `Int()`, so
/// sub-second milliseconds are truncated (`ms_to_min_text(1_200_999)` ==
/// `"20:00"`). Zero/empty yields `""`.
pub fn ms_to_min_text(milliseconds: u64) -> String {
    format_min_seconds(milliseconds / 1000)
}

fn format_min_seconds(total_seconds: u64) -> String {
    if total_seconds == 0 {
        return String::new();
    }
    format!("{}:{:02}", total_seconds / 60, total_seconds % 60)
}

pub(super) fn parse_u32_text(raw: &str) -> Option<u32> {
    let text = raw.trim();
    if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    text.parse::<u32>().ok()
}

pub(super) fn parse_u64_text(raw: &str) -> Option<u64> {
    let text = raw.trim();
    if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    text.parse::<u64>().ok()
}

/// Lenient decimal GUID parse: trims whitespace and accepts leading zeros
/// (which the canonical writer removes), but rejects signs and non-digits.
pub(super) fn parse_guid_text(raw: &str) -> Option<Guid> {
    let text = raw.trim();
    if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    text.parse::<u32>().ok().map(Guid::new)
}

pub(super) fn parse_positive_guid_text(raw: &str) -> Option<Guid> {
    parse_guid_text(raw).filter(|guid| guid.value() > 0)
}

pub(super) fn io_error(path: impl Into<PathBuf>, source: io::Error) -> DocklandsError {
    DocklandsError::Io {
        path: path.into(),
        source,
    }
}

pub(super) fn edit_error(source: XmlError) -> DocklandsError {
    DocklandsError::InvalidData {
        context: "XML edit".to_owned(),
        message: source.to_string(),
    }
}

fn read_bytes(path: &Path) -> Result<Vec<u8>, DocklandsError> {
    fs::read(path).map_err(|source| {
        if source.kind() == io::ErrorKind::NotFound {
            DocklandsError::MissingFile(path.to_path_buf())
        } else {
            io_error(path, source)
        }
    })
}

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

pub(super) fn unique_sibling(path: &Path, tag: &str) -> PathBuf {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "docklands".to_owned());
    let counter = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let unique = format!(".{name}.{tag}-{}-{counter}", std::process::id());
    match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.join(unique),
        _ => PathBuf::from(unique),
    }
}

pub(super) fn write_bytes_atomic(path: &Path, bytes: &[u8]) -> Result<(), DocklandsError> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|source| io_error(parent, source))?;
    }
    let temp = unique_sibling(path, "tmp");
    fs::write(&temp, bytes).map_err(|source| io_error(&temp, source))?;
    if let Err(source) = fs::rename(&temp, path) {
        let _ = fs::remove_file(&temp);
        return Err(io_error(path, source));
    }
    Ok(())
}

/// `BEAUTIFYXML` (44109)
pub(super) fn beautified(xml: &str, path: &Path) -> Result<String, DocklandsError> {
    beautify_modops(xml).map_err(|error| DocklandsError::InvalidData {
        context: path.display().to_string(),
        message: error.to_string(),
    })
}

pub(super) fn write_xml_atomic(path: &Path, document: &Document) -> Result<(), DocklandsError> {
    write_bytes_atomic(path, beautified(&document.to_string(), path)?.as_bytes())
}

/// Recursively copy `source` into `destination`, creating directories.
/// `skip` receives the path relative to `source` with `/` separators.
/// Returns the number of copied files. Symbolic links are rejected.
pub(super) fn copy_tree(
    source: &Path,
    destination: &Path,
    skip: &dyn Fn(&str) -> bool,
) -> Result<usize, DocklandsError> {
    copy_tree_inner(source, destination, "", skip)
}

fn copy_tree_inner(
    source: &Path,
    destination: &Path,
    relative: &str,
    skip: &dyn Fn(&str) -> bool,
) -> Result<usize, DocklandsError> {
    let metadata = fs::symlink_metadata(source).map_err(|error| {
        if error.kind() == io::ErrorKind::NotFound {
            DocklandsError::MissingFile(source.to_path_buf())
        } else {
            io_error(source, error)
        }
    })?;
    if metadata.file_type().is_symlink() {
        return Err(DocklandsError::InvalidData {
            context: source.display().to_string(),
            message: "symbolic links are not copied".to_owned(),
        });
    }
    if metadata.is_file() {
        if skip(relative) {
            return Ok(0);
        }
        if let Some(parent) = destination.parent() {
            fs::create_dir_all(parent).map_err(|error| io_error(parent, error))?;
        }
        fs::copy(source, destination).map_err(|error| io_error(source, error))?;
        return Ok(1);
    }
    if !metadata.is_dir() {
        return Ok(0);
    }
    fs::create_dir_all(destination).map_err(|error| io_error(destination, error))?;
    let mut files = 0usize;
    let entries = fs::read_dir(source).map_err(|error| io_error(source, error))?;
    let mut entries: Vec<_> = entries
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| io_error(source, error))?;
    entries.sort_by_cached_key(|entry| {
        modtool_core::files::windows_order_key(&entry.file_name().to_string_lossy())
    });
    for entry in entries {
        let name = entry.file_name().to_string_lossy().into_owned();
        let child = entry.path();
        let child_relative = if relative.is_empty() {
            name.clone()
        } else {
            format!("{relative}/{name}")
        };
        if skip(&child_relative) {
            continue;
        }
        files += copy_tree_inner(&child, &destination.join(&name), &child_relative, skip)?;
    }
    Ok(files)
}

pub(super) fn remove_dir_if_exists(path: &Path) -> Result<(), DocklandsError> {
    match fs::remove_dir_all(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(io_error(path, error)),
    }
}

/// Sorted directory listing `(file name, path)` for regular files.
pub(super) fn list_files(directory: &Path) -> Result<Vec<(String, PathBuf)>, DocklandsError> {
    let entries = match fs::read_dir(directory) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(io_error(directory, error)),
    };
    let mut result = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|error| io_error(directory, error))?;
        let path = entry.path();
        if path.is_file() {
            result.push((entry.file_name().to_string_lossy().into_owned(), path));
        }
    }
    result.sort_by_cached_key(|entry| modtool_core::files::windows_order_key(&entry.0));
    Ok(result)
}

pub(super) fn extension_is_xml(name: &str) -> bool {
    name.len() >= 4 && name[name.len() - 4..].eq_ignore_ascii_case(".xml")
}

fn contains_ascii_case_insensitive(text: &str, needle: &str) -> bool {
    text.to_ascii_lowercase()
        .contains(&needle.to_ascii_lowercase())
}

pub(super) fn is_trigger_xml_name(name: &str) -> bool {
    extension_is_xml(name) && contains_ascii_case_insensitive(name, IMPORT_TRADER_MARKER)
}

/// Validate a plain file-name component used in package markers and mod
/// folder names. Rejects empty names, separators, drive prefixes, `.`/`..`
/// and control characters.
pub(super) fn validate_plain_file_name(
    name: &str,
    require_xml: bool,
) -> Result<String, DocklandsError> {
    let name = name.trim();
    if name.is_empty()
        || name == "."
        || name == ".."
        || name.contains('/')
        || name.contains('\\')
        || name.contains(':')
        || name.chars().any(char::is_control)
    {
        return Err(DocklandsError::UnsafeFileName(name.to_owned()));
    }
    if require_xml && !extension_is_xml(name) {
        return Err(DocklandsError::UnsafeFileName(name.to_owned()));
    }
    Ok(name.to_owned())
}

/// Join a safe relative path (using `/` or `\` separators) below `base`,
/// rejecting `..`, absolute paths and drive prefixes.
pub(super) fn safe_join(base: &Path, relative: &str) -> Option<PathBuf> {
    let normalized = relative.replace('\\', "/");
    if normalized.is_empty() || normalized.starts_with('/') {
        return None;
    }
    let mut result = base.to_path_buf();
    for component in normalized.split('/') {
        if component.is_empty() || component == "." {
            continue;
        }
        if component == ".." || component.contains(':') {
            return None;
        }
        result.push(component);
    }
    Some(result)
}

pub(super) fn parse_xml_bytes(bytes: &[u8], path: &Path) -> Result<Document, DocklandsError> {
    let document = Document::parse_bytes(bytes).map_err(|source| DocklandsError::Xml {
        path: path.to_path_buf(),
        source,
    })?;
    if !document.is_well_formed() {
        let details = document
            .diagnostics()
            .iter()
            .map(|diagnostic| format!("{diagnostic:?}"))
            .collect::<Vec<_>>()
            .join("; ");
        return Err(DocklandsError::MalformedXml {
            path: path.to_path_buf(),
            details,
        });
    }
    Ok(document)
}

pub(super) fn read_xml_file(path: &Path) -> Result<Document, DocklandsError> {
    let bytes = read_bytes(path)?;
    parse_xml_bytes(&bytes, path)
}

pub(super) fn modops_root(document: &Document, path: &Path) -> Result<NodeId, DocklandsError> {
    let root = document
        .root_element()
        .ok_or_else(|| DocklandsError::MissingNode {
            element: "ModOps".to_owned(),
            context: path.display().to_string(),
        })?;
    if document.name(root) != Some("ModOps") {
        return Err(DocklandsError::MissingNode {
            element: "ModOps".to_owned(),
            context: format!(
                "{} (found {:?})",
                path.display(),
                document.name(root).unwrap_or("")
            ),
        });
    }
    Ok(root)
}

fn element_depth(document: &Document, node: NodeId) -> usize {
    let mut depth = 0usize;
    for ancestor in document.ancestors(node) {
        if document.node_kind(ancestor) == Some(NodeKind::Element) {
            depth += 1;
        }
    }
    depth
}

fn indent_for(depth: usize) -> String {
    "  ".repeat(depth)
}

/// Append a detached node below `parent` with deterministic 2-space
/// indentation, matching the layout of the shipped Docklands files.
///
/// Untouched existing whitespace is preserved; only the newline/indent text
/// nodes around the new child are created. The parent may be empty, compact or
/// already pretty-printed.
pub(super) fn append_pretty_child(
    document: &mut Document,
    parent: NodeId,
    child: NodeId,
) -> Result<(), XmlError> {
    let parent_depth = element_depth(document, parent);
    let child_indent = indent_for(parent_depth + 1);
    let parent_indent = indent_for(parent_depth);
    let has_trailing_whitespace = document.last_child(parent).is_some_and(|last| {
        document.node_kind(last) == Some(NodeKind::Text)
            && document
                .text_content(last)
                .is_some_and(|text| text.contains('\n') && text.chars().all(char::is_whitespace))
    });
    if !has_trailing_whitespace {
        document.append_text(parent, &format!("\n{child_indent}"))?;
    }
    document.append_child(parent, child)?;
    document.append_text(parent, &format!("\n{parent_indent}"))?;
    Ok(())
}

pub(super) fn append_pretty_element(
    document: &mut Document,
    parent: NodeId,
    name: &str,
    value: &str,
) -> Result<NodeId, XmlError> {
    let child = document.new_element(name)?;
    if !value.is_empty() {
        document.set_text_content(child, value)?;
    }
    append_pretty_child(document, parent, child)?;
    Ok(child)
}

pub(super) fn clear_children(document: &mut Document, parent: NodeId) -> Result<(), XmlError> {
    let children: Vec<NodeId> = document.children(parent).collect();
    for child in children {
        document.remove(child)?;
    }
    Ok(())
}

/// Find or create the direct-child chain `segments` starting at `start`.
pub(super) fn ensure_path(
    document: &mut Document,
    start: NodeId,
    segments: &[&str],
) -> Result<NodeId, XmlError> {
    let mut current = start;
    for segment in segments {
        current = match document.child(current, segment) {
            Some(existing) => existing,
            None => {
                let created = document.new_element(segment)?;
                append_pretty_child(document, current, created)?;
                created
            }
        };
    }
    Ok(current)
}

/// Set the text of a unique direct child, creating it when missing and
/// dropping duplicate scalar children so a save never accumulates them.
/// Returns `(changed_or_created, removed_duplicates)`.
pub(super) fn set_unique_child_text(
    document: &mut Document,
    parent: NodeId,
    name: &str,
    value: &str,
) -> Result<(bool, usize), XmlError> {
    let nodes: Vec<NodeId> = document.children_named(parent, name).collect();
    if nodes.is_empty() {
        append_pretty_element(document, parent, name, value)?;
        return Ok((true, 0));
    }
    let first = nodes[0];
    let current = document.text_content(first).map(|text| text.into_owned());
    let mut changed = false;
    if current.as_deref() != Some(value) {
        document.set_text_content(first, value)?;
        changed = true;
    }
    let mut removed = 0usize;
    for duplicate in nodes.into_iter().skip(1) {
        document.remove(duplicate)?;
        removed += 1;
    }
    Ok((changed, removed))
}

pub(super) fn remove_children_named(
    document: &mut Document,
    parent: NodeId,
    name: &str,
) -> Result<usize, XmlError> {
    let nodes: Vec<NodeId> = document.children_named(parent, name).collect();
    let count = nodes.len();
    for node in nodes {
        document.remove(node)?;
    }
    Ok(count)
}

fn sanitize_comment_text(raw: &str) -> String {
    let mut text: String = raw
        .chars()
        .map(|character| match character {
            '\r' | '\n' | '\t' => ' ',
            c if (c as u32) < 0x20 => ' ',
            c => c,
        })
        .collect();
    while text.contains("--") {
        text = text.replace("--", "- -");
    }
    // An XML comment must not end with '-'; drop trailing hyphens rather than
    // appending a space that `trim_end` would remove again.
    while text.ends_with('-') {
        text.pop();
    }
    text.trim_end().to_owned()
}

pub(super) fn append_comment_child(
    document: &mut Document,
    parent: NodeId,
    text: &str,
) -> Result<NodeId, XmlError> {
    let comment = document.new_comment(&sanitize_comment_text(text))?;
    append_pretty_child(document, parent, comment)?;
    Ok(comment)
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    const WINDOWS_ORDER: [&str; 8] = ["-m", "1", "a", "B1", "b10", "b9", "k", "_u"];

    #[test]
    fn copy_tree_visits_entries_in_windows_order() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("source");
        fs::create_dir(&source).unwrap();
        for name in WINDOWS_ORDER {
            fs::write(source.join(name), b"").unwrap();
        }
        let seen = RefCell::new(Vec::new());
        let copied = copy_tree(&source, &dir.path().join("target"), &|relative| {
            // `skip` is asked both in the folder loop and at the entry.
            if seen.borrow().last().map(String::as_str) != Some(relative) {
                seen.borrow_mut().push(relative.to_owned());
            }
            false
        })
        .unwrap();
        assert_eq!(copied, 8);
        assert_eq!(*seen.borrow(), WINDOWS_ORDER);
    }

    #[test]
    fn list_files_lists_in_windows_order() {
        let dir = tempfile::tempdir().unwrap();
        for name in WINDOWS_ORDER {
            fs::write(dir.path().join(name), b"").unwrap();
        }
        let names: Vec<String> = list_files(dir.path())
            .unwrap()
            .into_iter()
            .map(|(name, _)| name)
            .collect();
        assert_eq!(names, WINDOWS_ORDER);
    }
}
