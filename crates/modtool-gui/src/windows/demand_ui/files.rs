//! The copy of the population files in `Temp\Population` (75028).

use super::*;

pub(super) fn trimmed_text(doc: &Document, id: NodeId) -> Option<String> {
    doc.text_content(id).map(|text| text.trim().to_owned())
}

/// The element without spaces between its children, so that two of them can be compared.
pub(super) fn compact_xml(doc: &Document, node: NodeId) -> String {
    let name = doc.name(node).unwrap_or_default();
    let children: Vec<String> = doc
        .child_elements(node)
        .map(|child| compact_xml(doc, child))
        .collect();
    let content = if children.is_empty() {
        let text = trimmed_text(doc, node).unwrap_or_default();
        text.replace('&', "&amp;").replace('<', "&lt;")
    } else {
        children.concat()
    };
    format!("<{name}>{content}</{name}>")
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

fn is_link_or_reparse(metadata: &fs::Metadata) -> bool {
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

/// Case-insensitive lookup of a direct child of `parent`.
fn find_child_ci(parent: &Path, name: &str) -> Option<PathBuf> {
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
    sort_windows_order(&mut matches);
    matches.into_iter().next()
}

fn sort_windows_order(matches: &mut [PathBuf]) {
    matches.sort_by_cached_key(|path| {
        modtool_core::files::windows_order_key(
            &path.file_name().unwrap_or_default().to_string_lossy(),
        )
    });
}

pub(super) fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Ok(metadata) = fs::symlink_metadata(path)
        && is_link_or_reparse(&metadata)
    {
        return Err(format!("refusing to write through link {}", path.display()));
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
        return Err(format!("cannot write {}: {error}", temp.display()));
    }
    if let Err(error) = fs::rename(&temp, path) {
        let _ = fs::remove_file(&temp);
        return Err(format!("cannot replace {}: {error}", path.display()));
    }
    Ok(())
}

/// Paths of the working demand database (`$APPTEMP`, `$G_APPDIR`).
///
/// `app_dir` is the ModTool root (`@ScriptDir`, the folder containing
/// `EditorFiles`, `Temp` and `res`). Use a temporary directory for tests; the
/// shipped `ModTool_5.5` tree must stay read-only.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DemandLayout {
    /// `@ScriptDir`.
    pub app_dir: PathBuf,
}

impl DemandLayout {
    /// Layout rooted at the ModTool directory (`@ScriptDir`).
    pub fn new(app_dir: impl Into<PathBuf>) -> Self {
        Self {
            app_dir: app_dir.into(),
        }
    }

    /// `@ScriptDir`.
    pub fn app_dir(&self) -> &Path {
        &self.app_dir
    }

    /// `<app>/EditorFiles` (`$APPSOURCE`).
    pub fn editor_files(&self) -> PathBuf {
        self.app_dir.join("EditorFiles")
    }

    /// `<app>/EditorFiles/Population` (`$G_APPDIR & "\Population"`).
    pub fn population_source_dir(&self) -> PathBuf {
        self.editor_files().join("Population")
    }

    /// `<app>/Temp` (`$APPTEMP`).
    pub fn temp_dir(&self) -> PathBuf {
        self.app_dir.join("Temp")
    }

    /// `<app>/Temp/Population` (`$POPROOT`).
    pub fn population_temp_dir(&self) -> PathBuf {
        self.temp_dir().join("Population")
    }

    /// `<app>/Temp/Population/000000 [Demands].xml` (working demands DB).
    pub fn working_demands_path(&self) -> PathBuf {
        self.population_temp_dir().join("000000 [Demands].xml")
    }

    /// `<app>/Temp/Population/<building file>`.
    pub fn working_building_path(&self, file_name: &str) -> PathBuf {
        self.population_temp_dir().join(file_name)
    }
}

/// Result of [`ensure_population_copy`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PopulationCopyReport {
    /// The source folder was copied into `Temp/Population`.
    pub copied: bool,
    /// Files copied.
    pub files: usize,
    /// Bytes copied.
    pub bytes: u64,
    /// `Temp/Population` path (existing or created).
    pub destination: PathBuf,
    /// `EditorFiles/Population` does not exist (nothing copied).
    pub source_missing: bool,
}

/// The houses beside the houses of ModTool.
fn add_missing_houses(population: &Path) -> Result<(), String> {
    for (file, xml) in [
        (ARTISTA_HOUSE_FILE, artista_house()),
        (HACIENDA_ARTISTA_HOUSE_FILE, hacienda_artista_house()),
    ] {
        let path = population.join(file);
        if !path.exists() {
            write_atomic(&path, xml.as_bytes())?;
        }
    }
    Ok(())
}

/// `If Not FileExists($APPTEMP & "population") Then DirCopy($G_APPDIR &
/// "\Population", $APPTEMP & "Population", 1)` (75028).
///
/// * An existing `Temp/Population` (matched ASCII case-insensitively) is left
///   untouched.
/// * Only children of `<layout temp>/Population` are written; symlinks and
///   Windows reparse points are refused.
/// * A missing `EditorFiles/Population` returns `Ok` with
///   `source_missing = true` (the original ignored the failed `DirCopy`).
pub fn ensure_population_copy(layout: &DemandLayout) -> Result<PopulationCopyReport, String> {
    let temp_dir = layout.temp_dir();
    if let Some(existing) = find_child_ci(&temp_dir, "Population") {
        let metadata = fs::symlink_metadata(&existing)
            .map_err(|error| format!("cannot read {}: {error}", existing.display()))?;
        if !metadata.is_dir() || is_link_or_reparse(&metadata) {
            return Err(format!(
                "{} exists but is not a regular directory",
                existing.display()
            ));
        }
        add_missing_houses(&existing)?;
        return Ok(PopulationCopyReport {
            copied: false,
            destination: existing,
            ..PopulationCopyReport::default()
        });
    }
    let destination = layout.population_temp_dir();
    let source = layout.population_source_dir();
    let metadata = match fs::symlink_metadata(&source) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(PopulationCopyReport {
                copied: false,
                destination,
                source_missing: true,
                ..PopulationCopyReport::default()
            });
        }
        Err(error) => return Err(format!("cannot read {}: {error}", source.display())),
    };
    if is_link_or_reparse(&metadata) {
        return Err(format!("refusing to copy link {}", source.display()));
    }
    if !metadata.is_dir() {
        return Err(format!("{} is not a directory", source.display()));
    }
    let mut files = 0usize;
    let mut bytes = 0u64;
    if let Err(error) = copy_dir_report(&source, &destination, &mut files, &mut bytes) {
        // Do not leave a partial `Temp/Population` behind: a later call would
        // otherwise treat it as the existing working copy.
        let _ = fs::remove_dir_all(&destination);
        return Err(error);
    }
    add_missing_houses(&destination)?;
    modtool_features::buildmenu::write_game_demands(
        &layout.editor_files(),
        &layout.working_demands_path(),
    )
    .map_err(|error| error.to_string())?;
    Ok(PopulationCopyReport {
        copied: true,
        files,
        bytes,
        destination,
        source_missing: false,
    })
}

fn copy_dir_report(
    source: &Path,
    destination: &Path,
    files: &mut usize,
    bytes: &mut u64,
) -> Result<(), String> {
    let metadata = fs::symlink_metadata(source)
        .map_err(|error| format!("cannot read {}: {error}", source.display()))?;
    if is_link_or_reparse(&metadata) {
        return Err(format!("refusing to copy link {}", source.display()));
    }
    fs::create_dir_all(destination)
        .map_err(|error| format!("cannot create {}: {error}", destination.display()))?;
    let mut entries: Vec<_> = fs::read_dir(source)
        .map_err(|error| format!("cannot list {}: {error}", source.display()))?
        .filter_map(Result::ok)
        .collect();
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let path = entry.path();
        let metadata = fs::symlink_metadata(&path)
            .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
        if is_link_or_reparse(&metadata) {
            return Err(format!("refusing to copy link {}", path.display()));
        }
        let target = destination.join(entry.file_name());
        if metadata.is_dir() {
            copy_dir_report(&path, &target, files, bytes)?;
        } else if metadata.is_file() {
            fs::copy(&path, &target)
                .map_err(|error| format!("cannot copy {}: {error}", target.display()))?;
            *files += 1;
            *bytes += metadata.len();
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn child_matches_sort_like_windows_folder() {
        let names = ["-m", "1", "a", "B1", "b10", "b9", "k", "_u"];
        let mut paths: Vec<PathBuf> = names
            .iter()
            .map(|name| Path::new("Population").join(name))
            .collect();
        sort_windows_order(&mut paths);
        let sorted: Vec<&str> = paths
            .iter()
            .filter_map(|path| path.file_name().and_then(|name| name.to_str()))
            .collect();
        assert_eq!(sorted, names);
    }
}
