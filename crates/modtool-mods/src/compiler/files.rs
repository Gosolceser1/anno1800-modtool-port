//! Reads and writes the files of a mod

use super::*;

/// Compile a project directory and write the ready mod folder (no overwrite).
pub fn compile_to_mod_folder(
    project_dir: &Path,
    out_dir: &Path,
    options: &CompileOptions,
) -> Result<CompileOutcome, CompileError> {
    compile_to_mod_folder_with(project_dir, out_dir, options, &WriteOptions::default())
}

/// Compile a project directory and write the ready mod folder with explicit
/// compile and write options.
pub fn compile_to_mod_folder_with(
    project_dir: &Path,
    out_dir: &Path,
    compile_options: &CompileOptions,
    write_options: &WriteOptions,
) -> Result<CompileOutcome, CompileError> {
    let compiled = compile_project(project_dir, compile_options)?;
    let written = compiled.write_to_folder_with(out_dir, write_options)?;
    Ok(CompileOutcome { compiled, written })
}

pub(super) fn validate_relative(raw: &str) -> Result<SafeRelativePath, CompileError> {
    SafeRelativePath::parse(raw).map_err(|error| CompileError::UnsafeEntry {
        path: raw.to_owned(),
        reason: error.to_string(),
    })
}

pub(super) fn relative_path(raw: &str) -> Result<PathBuf, CompileError> {
    Ok(validate_relative(raw)?.as_path())
}

fn read_sorted_entries(dir: &Path) -> Result<Vec<(String, PathBuf)>, CompileError> {
    let mut entries = Vec::new();
    let read = fs::read_dir(dir).map_err(|source| CompileError::Io {
        path: dir.to_path_buf(),
        source,
    })?;
    for entry in read {
        let entry = entry.map_err(|source| CompileError::Io {
            path: dir.to_path_buf(),
            source,
        })?;
        let file_name = entry.file_name();
        let Some(name) = file_name.to_str() else {
            return Err(CompileError::UnsafeEntry {
                path: format!("{}/{}", dir.display(), file_name.to_string_lossy()),
                reason: "file name is not valid UTF-8".to_owned(),
            });
        };
        entries.push((name.to_owned(), entry.path()));
    }
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(entries)
}

fn is_xml_file(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("xml"))
}

pub(super) fn scan_fragments(
    dir: &Path,
    prefix: &str,
    recursive: bool,
    out: &mut Vec<(String, PathBuf)>,
) -> Result<(), CompileError> {
    for (name, path) in read_sorted_entries(dir)? {
        let rel = if prefix.is_empty() {
            name.clone()
        } else {
            format!("{prefix}/{name}")
        };
        // Root `data/` is reserved for resources (handled separately).
        if prefix.is_empty() && name == "data" {
            continue;
        }
        let meta = fs::symlink_metadata(&path).map_err(|source| CompileError::Io {
            path: path.clone(),
            source,
        })?;
        let is_xml = is_xml_file(&path);
        if is_link_or_reparse(&meta) {
            // A link is only a problem when the compiler would read through
            // it: selected XML files and directories it would recurse into
            // (directories named `data` are always skipped here).
            let traversed_dir = recursive
                && !name.eq_ignore_ascii_case("data")
                && fs::metadata(&path)
                    .map(|target| target.is_dir())
                    .unwrap_or(false);
            if is_xml || traversed_dir {
                return Err(CompileError::UnsafeEntry {
                    path: rel,
                    reason: "symbolic links and reparse points are not allowed in mod projects"
                        .to_owned(),
                });
            }
            continue;
        }
        if meta.is_dir() {
            if recursive {
                if name.eq_ignore_ascii_case("data") {
                    continue;
                }
                validate_relative(&rel)?;
                scan_fragments(&path, &rel, recursive, out)?;
            }
        } else if meta.is_file() && is_xml {
            validate_relative(&rel)?;
            out.push((rel, path));
        }
    }
    Ok(())
}

pub(super) fn walk_resources(
    dir: &Path,
    prefix: &str,
    out: &mut Vec<CompiledResource>,
) -> Result<(), CompileError> {
    for (name, path) in read_sorted_entries(dir)? {
        let rel = format!("{prefix}/{name}");
        let safe = validate_relative(&rel)?;
        let meta = fs::symlink_metadata(&path).map_err(|source| CompileError::Io {
            path: path.clone(),
            source,
        })?;
        if is_link_or_reparse(&meta) {
            return Err(CompileError::UnsafeEntry {
                path: rel,
                reason: "symbolic links and reparse points are not allowed in mod projects"
                    .to_owned(),
            });
        }
        if meta.is_dir() {
            walk_resources(&path, &rel, out)?;
        } else if meta.is_file() {
            let normalized = safe.as_slash_string();
            // PACKMOD deletes the copied assets.xml before writing the
            // compiled one; do not carry a stale copy as a resource.
            if normalized.eq_ignore_ascii_case(ASSETS_XML_RELATIVE_PATH) {
                continue;
            }
            out.push(CompiledResource {
                relative_path: normalized,
                source_path: path,
                size: meta.len(),
            });
        } else {
            return Err(CompileError::UnsafeEntry {
                path: rel,
                reason: "unsupported file type in project resources".to_owned(),
            });
        }
    }
    Ok(())
}

pub(super) fn write_new_file(path: &Path, bytes: &[u8]) -> Result<(), CompileError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|source| CompileError::Io {
            path: parent.to_path_buf(),
            source,
        })?;
    }
    fs::write(path, bytes).map_err(|source| CompileError::Io {
        path: path.to_path_buf(),
        source,
    })
}
