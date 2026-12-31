//! "Checked output folders and writing."

use super::*;

/// Validate the output root and return its lexically normalized absolute
/// path. Rejects:
/// * empty paths and filesystem roots;
/// * the current working directory or any of its ancestors;
/// * an output root that exists as a non-directory;
/// * an output root that contains (or is) a source XML file, resolved both
///   lexically and through canonicalization when the paths exist.
///
/// This is the explicit guard the legacy program lacked before an optional
/// recursive delete (`-y`).
pub fn validate_output_root(
    out_dir: &Path,
    source: &LocalSource,
) -> Result<PathBuf, LegacySplitError> {
    let out = absolute_lexical(out_dir)
        .ok_or_else(|| LegacySplitError::UnsafeOutputRoot(format!("invalid path {out_dir:?}")))?;
    if is_filesystem_root(&out) {
        return Err(LegacySplitError::UnsafeOutputRoot(format!(
            "{} is a filesystem root",
            out.display()
        )));
    }
    if let Ok(cwd) = std::env::current_dir()
        && let Some(cwd) = absolute_lexical(&cwd)
        && cwd.starts_with(&out)
    {
        return Err(LegacySplitError::UnsafeOutputRoot(format!(
            "{} is the current working directory or one of its ancestors",
            out.display()
        )));
    }
    if out.exists() && !out.is_dir() {
        return Err(LegacySplitError::UnsafeOutputRoot(format!(
            "{} exists and is not a directory",
            out.display()
        )));
    }
    let mut sources: Vec<&Path> = vec![
        source.assets.as_path(),
        source.templates.as_path(),
        source.properties.as_path(),
    ];
    if let Some(texts) = &source.texts {
        sources.push(texts.as_path());
    }
    for source_path in &sources {
        if let Some(source_abs) = absolute_lexical(source_path)
            && source_abs.starts_with(&out)
        {
            return Err(LegacySplitError::UnsafeOutputRoot(format!(
                "{} contains source file {}",
                out.display(),
                source_abs.display()
            )));
        }
    }
    if let Ok(out_canonical) = fs::canonicalize(&out) {
        for source_path in &sources {
            if let Ok(source_canonical) = fs::canonicalize(source_path)
                && source_canonical.starts_with(&out_canonical)
            {
                return Err(LegacySplitError::UnsafeOutputRoot(format!(
                    "{} (resolved {}) contains source file {}",
                    out.display(),
                    out_canonical.display(),
                    source_canonical.display()
                )));
            }
        }
    }
    Ok(out)
}

/// Make a path absolute and resolve `.` / `..` without touching the
/// filesystem (symlinks are checked separately in [`validate_output_root`]).
pub fn absolute_lexical(path: &Path) -> Option<PathBuf> {
    if path.as_os_str().is_empty() {
        return None;
    }
    let absolute = std::path::absolute(path).ok()?;
    let mut normalized = PathBuf::new();
    for component in absolute.components() {
        match component {
            Component::Prefix(prefix) => normalized.push(prefix.as_os_str()),
            Component::RootDir => normalized.push(Component::RootDir.as_os_str()),
            Component::CurDir => {}
            Component::ParentDir => {
                normalized.pop();
            }
            Component::Normal(part) => normalized.push(part),
        }
    }
    Some(normalized)
}

fn is_filesystem_root(path: &Path) -> bool {
    path.parent().is_none()
}

/// Create or replace the output root according to the overwrite policy.
/// Returns whether an existing non-empty folder was deleted.
pub(super) fn prepare_output_root(
    out: &Path,
    policy: OverwritePolicy,
) -> Result<bool, LegacySplitError> {
    let mut replaced = false;
    if out.exists() {
        if !out.is_dir() {
            return Err(LegacySplitError::UnsafeOutputRoot(format!(
                "{} exists and is not a directory",
                out.display()
            )));
        }
        let mut entries = fs::read_dir(out).map_err(|source| LegacySplitError::Io {
            path: out.to_path_buf(),
            source,
        })?;
        if entries.next().is_some() {
            match policy {
                OverwritePolicy::FailIfNotEmpty => {
                    return Err(LegacySplitError::OutputNotEmpty(out.to_path_buf()));
                }
                OverwritePolicy::ReplaceOutputRoot => {
                    fs::remove_dir_all(out).map_err(|source| LegacySplitError::Io {
                        path: out.to_path_buf(),
                        source,
                    })?;
                    replaced = true;
                }
            }
        }
    }
    fs::create_dir_all(out).map_err(|source| LegacySplitError::Io {
        path: out.to_path_buf(),
        source,
    })?;
    Ok(replaced)
}

/// Validate explicit modtool targets and return them lexically absolute.
pub(super) fn validate_modtool_targets(
    targets: &ModToolTargets,
) -> Result<(PathBuf, Option<PathBuf>), LegacySplitError> {
    let sibling = absolute_lexical(&targets.sibling_root).ok_or_else(|| {
        LegacySplitError::UnsafeOutputRoot(format!(
            "invalid modtool sibling root {:?}",
            targets.sibling_root
        ))
    })?;
    if is_filesystem_root(&sibling) {
        return Err(LegacySplitError::UnsafeOutputRoot(format!(
            "modtool sibling root {} is a filesystem root",
            sibling.display()
        )));
    }
    if sibling.exists() && !sibling.is_dir() {
        return Err(LegacySplitError::UnsafeOutputRoot(format!(
            "modtool sibling root {} exists and is not a directory",
            sibling.display()
        )));
    }
    let Some(collection_path) = &targets.collection_path else {
        return Ok((sibling, None));
    };
    let collection = absolute_lexical(collection_path).ok_or_else(|| {
        LegacySplitError::UnsafePath(format!("invalid collection.xml path {collection_path:?}"))
    })?;
    if is_filesystem_root(&collection) || collection.file_name().is_none() {
        return Err(LegacySplitError::UnsafePath(format!(
            "collection.xml path {} does not name a file",
            collection.display()
        )));
    }
    if collection.exists() && collection.is_dir() {
        return Err(LegacySplitError::UnsafePath(format!(
            "collection.xml path {} is a directory",
            collection.display()
        )));
    }
    Ok((sibling, Some(collection)))
}

/// Write `bytes` to `root/relative`, validating `relative` as a safe relative
/// path and creating parent directories (C# `Directory.CreateDirectory`).
pub(super) fn write_relative_file(
    root: &Path,
    relative: &str,
    bytes: &[u8],
) -> Result<(), LegacySplitError> {
    let safe = SafeRelativePath::parse(relative)
        .map_err(|_| LegacySplitError::UnsafePath(relative.to_owned()))?;
    let target = root.join(safe.as_path());
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent).map_err(|source| LegacySplitError::Io {
            path: parent.to_path_buf(),
            source,
        })?;
    }
    fs::write(&target, bytes).map_err(|source| LegacySplitError::Io {
        path: target,
        source,
    })
}

pub(super) fn save_legacy_document(
    document: &Document,
    path: &Path,
) -> Result<(), LegacySplitError> {
    let xml = serialize_legacy_document(document);
    fs::write(path, xml.as_bytes()).map_err(|source| LegacySplitError::Io {
        path: path.to_path_buf(),
        source,
    })
}
