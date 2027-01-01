//! Reading, copying and moving mod folders.

use super::*;

/// `SORTER()` (67472–67476): `"_"` while `$G_MODTOOL_FIRST` is non-zero,
/// otherwise the empty string.
pub fn sorter(modtool_first: bool) -> &'static str {
    if modtool_first { "_" } else { "" }
}

/// Case-insensitive substring test (AutoIt `StringInStr` default).
pub(super) fn contains_ci(haystack: &str, needle: &str) -> bool {
    if needle.is_empty() {
        return true;
    }
    haystack
        .to_ascii_lowercase()
        .contains(&needle.to_ascii_lowercase())
}

/// ASCII case-insensitive prefix test.
pub(super) fn starts_with_ci(haystack: &str, prefix: &str) -> bool {
    haystack.len() >= prefix.len()
        && haystack.as_bytes()[..prefix.len()].eq_ignore_ascii_case(prefix.as_bytes())
}

pub(super) fn strip_leading(value: &str, character: char) -> &str {
    value.trim_start_matches(character)
}

/// Validate that `name` is a single portable folder/file name: no separators,
/// drive/stream colons, `..`/`.`, wildcards, control characters, trailing dot
/// or space, and no Windows-reserved device name.
pub fn validate_mod_folder_name(name: &str) -> Result<(), ModManagerError> {
    let parsed = SafeRelativePath::parse(name)
        .map_err(|_| ModManagerError::InvalidFolderName(name.to_owned()))?;
    if parsed.components().len() != 1 || parsed.components()[0] != name || name.contains('*') {
        return Err(ModManagerError::InvalidFolderName(name.to_owned()));
    }
    Ok(())
}

/// Validate a decimal GUID (`> 0`) used by `MODDELETE`.
pub(super) fn validate_guid(guid: &str) -> Result<&str, ModManagerError> {
    let trimmed = guid.trim();
    if trimmed.is_empty() || !trimmed.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(ModManagerError::InvalidGuid(guid.to_owned()));
    }
    if trimmed.bytes().all(|byte| byte == b'0') {
        return Err(ModManagerError::InvalidGuid(guid.to_owned()));
    }
    Ok(trimmed)
}

/// Normalize a GUID key for comparisons and compatibility lookups: trim
/// whitespace and strip leading zeros from purely numeric values.
pub(super) fn normalize_guid_key(value: &str) -> String {
    let trimmed = value.trim();
    if !trimmed.is_empty() && trimmed.bytes().all(|byte| byte.is_ascii_digit()) {
        let stripped = trimmed.trim_start_matches('0');
        if stripped.is_empty() {
            "0".to_owned()
        } else {
            stripped.to_owned()
        }
    } else {
        trimmed.to_owned()
    }
}

pub(super) fn guids_equal(left: &str, right: &str) -> bool {
    let left = left.trim();
    let right = right.trim();
    if !left.is_empty()
        && !right.is_empty()
        && left.bytes().all(|byte| byte.is_ascii_digit())
        && right.bytes().all(|byte| byte.is_ascii_digit())
    {
        normalize_guid_key(left) == normalize_guid_key(right)
    } else {
        left.eq_ignore_ascii_case(right)
    }
}

pub(super) fn is_link_or_reparse(metadata: &fs::Metadata) -> bool {
    if metadata.file_type().is_symlink() {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        if metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return true;
        }
    }
    false
}

/// The order in which Windows lists a folder (and `_FILELISTTOARRAY` with it):
/// upper case letters are compared, so `_` comes after `Z`.
pub(crate) fn sort_names(names: &mut [String]) {
    names.sort_by_cached_key(|name| modtool_core::files::windows_order_key(name));
}

/// Immediate directory names of `dir` in folder order, excluding
/// symlinks/reparse points. Missing directories yield an empty list.
pub fn list_child_dirs(dir: &Path) -> Vec<String> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .filter_map(Result::ok)
        .filter(|entry| {
            entry
                .file_type()
                .map(|kind| kind.is_dir() && !kind.is_symlink())
                .unwrap_or(false)
        })
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| validate_mod_folder_name(name).is_ok())
        .collect();
    sort_names(&mut names);
    names
}

/// Immediate entry names (files and directories, excluding symlinks) sorted
/// case-insensitively; `_FILELISTTOARRAY` order is OS dependent in AutoIt.
pub(super) fn list_child_entries(dir: &Path) -> Vec<String> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .filter_map(Result::ok)
        .filter(|entry| {
            entry
                .file_type()
                .map(|kind| !kind.is_symlink())
                .unwrap_or(false)
        })
        .filter_map(|entry| entry.file_name().into_string().ok())
        .collect();
    sort_names(&mut names);
    names
}

/// Resolve `name` directly under `parent`, falling back to an ASCII
/// case-insensitive match (`modinfo.Json`/`modinfo.json` on non-Windows).
pub(super) fn find_child_ci(parent: &Path, name: &str) -> Option<PathBuf> {
    let direct = parent.join(name);
    if direct.exists() {
        return Some(direct);
    }
    let entries = fs::read_dir(parent).ok()?;
    let mut matches: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .filter(|entry| {
            entry
                .file_name()
                .to_str()
                .is_some_and(|candidate| candidate.eq_ignore_ascii_case(name))
        })
        .map(|entry| entry.path())
        .collect();
    matches.sort();
    matches.into_iter().next()
}

/// `<mod folder>/data/config/export/main/asset/assets.xml`.
pub fn assets_xml_in(mod_folder: &Path) -> PathBuf {
    let mut path = mod_folder.to_path_buf();
    for component in ASSETS_XML_RELATIVE.split('/') {
        path.push(component);
    }
    path
}

pub(super) fn trimmed_text(doc: &Document, id: NodeId) -> String {
    doc.text_content(id)
        .map(|text| text.trim().to_owned())
        .unwrap_or_default()
}

pub(super) fn elements_including_root<'a>(
    doc: &'a Document,
    name: &'a str,
) -> impl Iterator<Item = NodeId> + 'a {
    let root = doc.root();
    let first = doc
        .root_element()
        .filter(|&element| doc.name(element) == Some(name));
    first.into_iter().chain(doc.descendants_named(root, name))
}

/// Read and tolerantly parse an XML file. `Ok(None)` for missing, empty,
/// unparseable or root-less documents (MSXML `_XMLFILEOPEN(...) = -1`).
pub(super) fn read_xml_document(path: &Path) -> Result<Option<Document>, ModManagerError> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if is_not_found(&error) => return Ok(None),
        Err(error) => return Err(io_error(path, error)),
    };
    if bytes.is_empty() {
        return Ok(None);
    }
    let Ok(doc) = Document::parse_bytes(&bytes) else {
        return Ok(None);
    };
    if doc.root_element().is_none() {
        return Ok(None);
    }
    Ok(Some(doc))
}

/// All `//Standard/GUID` values in document order (`MODGETGUID`).
pub(super) fn all_standard_guids(doc: &Document) -> Vec<String> {
    let mut guids = Vec::new();
    for standard in elements_including_root(doc, "Standard") {
        for guid in doc.children_named(standard, "GUID") {
            guids.push(trimmed_text(doc, guid));
        }
    }
    guids
}

/// First `//Values/Standard/GUID` value (used by `MODFIND`).
pub(super) fn first_values_standard_guid(doc: &Document) -> Option<String> {
    for values in elements_including_root(doc, "Values") {
        if let Some(node) = doc.find_path(values, &["Standard", "GUID"]) {
            return Some(trimmed_text(doc, node));
        }
    }
    None
}

/// First `//Asset/Values/Standard/GUID` value (used by `MODDELETE`).
pub(super) fn first_asset_guid(doc: &Document) -> Option<String> {
    for asset in elements_including_root(doc, "Asset") {
        if let Some(node) = doc.find_path(asset, &["Values", "Standard", "GUID"]) {
            return Some(trimmed_text(doc, node));
        }
    }
    None
}

/// First `ModOp` descendant (XPath `//ModOp[1]` when all ModOps are siblings).
pub(super) fn first_modop(doc: &Document) -> Option<NodeId> {
    elements_including_root(doc, "ModOp").next()
}

/// `//ModOp[1]/Asset/<path>` text.
pub(crate) fn first_modop_asset_path(doc: &Document, path: &[&str]) -> Option<String> {
    let modop = first_modop(doc)?;
    let asset = doc.child(modop, "Asset")?;
    let target = doc.find_path(asset, path)?;
    Some(trimmed_text(doc, target))
}

/// Write a file completely or not at all; links are refused.
pub(super) fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), ModManagerError> {
    if let Ok(metadata) = fs::symlink_metadata(path)
        && is_link_or_reparse(&metadata)
    {
        return Err(ModManagerError::Symlink(path.to_path_buf()));
    }
    let file_name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file".to_owned());
    let pid = std::process::id();
    let mut temp = path.with_file_name(format!(".{file_name}.tmp-{pid}"));
    let mut attempt = 0u32;
    while temp.exists() {
        attempt += 1;
        temp = path.with_file_name(format!(".{file_name}.tmp-{pid}-{attempt}"));
    }
    if let Err(error) = fs::write(&temp, bytes) {
        let _ = fs::remove_file(&temp);
        return Err(io_error(&temp, error));
    }
    if let Err(error) = fs::rename(&temp, path) {
        let _ = fs::remove_file(&temp);
        return Err(io_error(path, error));
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct CopyStats {
    files: usize,
    bytes: u64,
}

/// Recursively copy `source` into `destination`, creating directories and
/// overwriting existing files (`DirCopy(source, destination, 1)` merge
/// semantics; files in `destination` that are not in `source` are kept).
/// Symlinks/reparse points are refused.
pub(crate) fn copy_dir_merge(
    source: &Path,
    destination: &Path,
) -> Result<CopyStats, ModManagerError> {
    let metadata = fs::symlink_metadata(source).map_err(|error| io_error(source, error))?;
    if is_link_or_reparse(&metadata) {
        return Err(ModManagerError::Symlink(source.to_path_buf()));
    }
    if !metadata.is_dir() {
        return Err(ModManagerError::NotADirectory(source.to_path_buf()));
    }
    fs::create_dir_all(destination).map_err(|error| io_error(destination, error))?;
    let mut entries: Vec<_> = fs::read_dir(source)
        .map_err(|error| io_error(source, error))?
        .filter_map(Result::ok)
        .collect();
    entries.sort_by_cached_key(|entry| {
        modtool_core::files::windows_order_key(&entry.file_name().to_string_lossy())
    });
    let mut stats = CopyStats::default();
    for entry in entries {
        let path = entry.path();
        let metadata = fs::symlink_metadata(&path).map_err(|error| io_error(&path, error))?;
        if is_link_or_reparse(&metadata) {
            return Err(ModManagerError::Symlink(path));
        }
        let target = destination.join(entry.file_name());
        if metadata.is_dir() {
            let nested = copy_dir_merge(&path, &target)?;
            stats.files += nested.files;
            stats.bytes += nested.bytes;
        } else if metadata.is_file() {
            let bytes = fs::copy(&path, &target).map_err(|error| io_error(&target, error))?;
            stats.files += 1;
            stats.bytes += bytes;
        }
    }
    Ok(stats)
}

/// Result of moving/renaming a mod folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModMoveOutcome {
    /// Source folder.
    pub from: PathBuf,
    /// Destination folder.
    pub to: PathBuf,
    /// An existing destination folder was removed first (explicit
    /// `overwrite`).
    pub replaced_existing: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn list_child_dirs_uses_windows_folder_order() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["-m", "1", "a", "B1", "b10", "b9", "k", "_u", "ß"] {
            fs::create_dir(dir.path().join(name)).unwrap();
        }
        let names = list_child_dirs(dir.path());
        assert_eq!(names, ["-m", "1", "a", "B1", "b10", "b9", "k", "_u", "ß"]);
    }

    #[test]
    fn copy_dir_merge_visits_entries_in_windows_order() {
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("source");
        let destination = temp.path().join("destination");
        let names = ["-m", "1", "a", "B1", "b10", "b9", "k", "_u"];
        fs::create_dir_all(&source).unwrap();
        fs::create_dir_all(&destination).unwrap();
        for name in names {
            fs::create_dir(source.join(name)).unwrap();
        }
        for name in ["a", "B1", "b10", "b9", "k", "_u"] {
            fs::write(destination.join(name), b"block").unwrap();
        }
        let error = copy_dir_merge(&source, &destination).unwrap_err();
        let expected = destination.join("a");
        match error {
            ModManagerError::Io { path, .. } => assert_eq!(path, expected),
            other => panic!("unexpected error: {other:?}"),
        }
    }
}
