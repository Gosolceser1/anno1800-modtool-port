//! What an installation will do: checking the source folder and the target.

use super::*;

impl ModStore {
    pub(super) fn preflight(&self, request: &InstallRequest) -> Result<Preflight, StoreError> {
        validate_root(&self.root)?;
        if let Some(metadata) = &request.metadata {
            metadata.validate()?;
        }

        let source = request.source.clone();
        match fs::metadata(&source) {
            Ok(meta) if meta.is_dir() => {}
            Ok(_) => return Err(StoreError::SourceNotDirectory(source)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Err(StoreError::SourceMissing(source));
            }
            Err(error) => {
                return Err(StoreError::Io {
                    path: source,
                    source: error,
                });
            }
        }
        let name = match &request.name {
            Some(name) => validate_mod_name(name)?,
            None => {
                let raw = source
                    .file_name()
                    .and_then(|name| name.to_str())
                    .ok_or_else(|| StoreError::InvalidModName(source.display().to_string()))?;
                validate_mod_name(raw)?
            }
        };
        let target = self.root.join(&name);
        check_overlap(&source, &self.root, &name)?;

        let tree = walk_source(&source)?;
        let assets_source = tree
            .files
            .iter()
            .find(|file| file.relative_path == ASSETS_XML_RELATIVE_PATH)
            .ok_or_else(|| StoreError::MissingAssetsXml(source.join(ASSETS_XML_RELATIVE_PATH)))?;
        let assets_original = fs::read(&assets_source.path).map_err(|error| StoreError::Io {
            path: assets_source.path.clone(),
            source: error,
        })?;
        let document = ModOpsDocument::parse_bytes(&assets_original).map_err(|error| {
            StoreError::InvalidAssetsXml(vec![ModOpsIssue {
                severity: crate::modops::Severity::Error,
                code: crate::modops::IssueCode::Xml,
                message: error.to_string(),
                op: None,
            }])
        })?;
        if document.has_errors() {
            return Err(StoreError::InvalidAssetsXml(document.issues().to_vec()));
        }
        let xml_warnings: Vec<ModOpsIssue> = document.warnings().cloned().collect();
        let guids_used: Vec<Guid> = document.standard_guids().to_vec();

        let mut prepared_assets = assets_original;
        let mut modtool_comment_inserted = false;
        let mut tag_bytes: Option<Vec<u8>> = None;
        let mut desc_bytes: Option<Vec<u8>> = None;
        let metadata = request.metadata.as_ref();
        if let Some(metadata) = metadata {
            let (bytes, inserted) = metadata.apply_modtool_comment(&document)?;
            prepared_assets = bytes;
            modtool_comment_inserted = inserted;
            tag_bytes = Some(metadata.tag_contents(&guids_used).into_bytes());
            if let Some(desc) = metadata.desc_contents() {
                desc_bytes = Some(desc.as_bytes().to_vec());
            }
        }
        let mut modinfo_bytes: Option<Vec<u8>> = None;
        if let Some(modinfo) = &request.modinfo {
            modinfo.validate()?;
            modinfo_bytes = Some(modinfo.to_json_string()?.into_bytes());
        }

        let mut writes: Vec<PendingWrite> = Vec::new();
        for file in &tree.files {
            let relative_path = file.relative_path.clone();
            if relative_path == ASSETS_XML_RELATIVE_PATH {
                writes.push(PendingWrite {
                    relative_path,
                    kind: ModFileKind::AssetsXml,
                    payload: PendingPayload::Bytes(prepared_assets.clone()),
                });
                continue;
            }
            if metadata.is_some() && relative_path == MODTOOL_TAG_FILE {
                continue;
            }
            if metadata.is_some() && desc_bytes.is_some() && relative_path == MODTOOL_DESC_FILE {
                continue;
            }
            if modinfo_bytes.is_some() && relative_path == MODINFO_FILE {
                continue;
            }
            let kind = match relative_path.as_str() {
                MODTOOL_TAG_FILE => ModFileKind::ModToolTag,
                MODTOOL_DESC_FILE => ModFileKind::ModToolDesc,
                MODINFO_FILE => ModFileKind::ModInfo,
                _ => ModFileKind::Resource,
            };
            writes.push(PendingWrite {
                relative_path,
                kind,
                payload: PendingPayload::Copy(file.path.clone()),
            });
        }
        if let Some(bytes) = tag_bytes {
            writes.push(PendingWrite {
                relative_path: MODTOOL_TAG_FILE.to_owned(),
                kind: ModFileKind::ModToolTag,
                payload: PendingPayload::Bytes(bytes),
            });
        }
        if let Some(bytes) = desc_bytes {
            writes.push(PendingWrite {
                relative_path: MODTOOL_DESC_FILE.to_owned(),
                kind: ModFileKind::ModToolDesc,
                payload: PendingPayload::Bytes(bytes),
            });
        }
        if let Some(bytes) = modinfo_bytes {
            writes.push(PendingWrite {
                relative_path: MODINFO_FILE.to_owned(),
                kind: ModFileKind::ModInfo,
                payload: PendingPayload::Bytes(bytes),
            });
        }
        writes.sort_by(|a, b| a.relative_path.cmp(&b.relative_path));

        let mut files: Vec<ModFile> = Vec::with_capacity(writes.len());
        for write in &writes {
            let (size, sha256) = match &write.payload {
                PendingPayload::Bytes(bytes) => (bytes.len() as u64, sha256_bytes(bytes)),
                PendingPayload::Copy(path) => {
                    sha256_file(path).map_err(|source| StoreError::Io {
                        path: path.clone(),
                        source,
                    })?
                }
            };
            files.push(ModFile {
                relative_path: write.relative_path.clone(),
                size,
                sha256,
                kind: write.kind,
            });
        }

        let mut backup_path = None;
        let action = match symlink_metadata_opt(&target).map_err(|source| StoreError::Io {
            path: target.clone(),
            source,
        })? {
            Some(meta) => {
                if is_link_or_reparse(&meta) {
                    return Err(StoreError::TargetUnsafe(target));
                }
                match request.collision {
                    CollisionPolicy::Error => return Err(StoreError::TargetExists(target)),
                    CollisionPolicy::Skip => InstallAction::Skip,
                    CollisionPolicy::Backup => {
                        backup_path = Some(first_free_backup_path(&self.root, &name)?);
                        InstallAction::Backup
                    }
                    CollisionPolicy::Replace => InstallAction::Replace,
                }
            }
            None => InstallAction::Install,
        };

        let tag_contents = metadata.map(|metadata| metadata.tag_contents(&guids_used));
        let desc_contents =
            metadata.and_then(|metadata| metadata.desc_contents().map(str::to_owned));
        let modinfo_contents = request
            .modinfo
            .as_ref()
            .map(|modinfo| modinfo.to_json_string())
            .transpose()?;
        let plan = ModPlan {
            root: self.root.clone(),
            source: source.clone(),
            name,
            target,
            action,
            backup_path,
            files,
            directories: tree.dirs.clone(),
            metadata: request.metadata.clone(),
            tag_contents,
            desc_contents,
            modinfo: request.modinfo.clone(),
            modinfo_contents,
            modtool_comment_inserted,
            guids_used,
            xml_warnings,
        };
        Ok(Preflight {
            plan,
            writes,
            dirs: tree.dirs,
        })
    }
}

/// Validate a single destination folder name (no separators, traversal,
/// reserved names, trailing dots/spaces, hidden or backup-like names).
pub fn validate_mod_name(name: &str) -> Result<String, StoreError> {
    let safe =
        SafeRelativePath::parse(name).map_err(|_| StoreError::InvalidModName(name.to_owned()))?;
    if safe.components().len() != 1 || safe.as_slash_string() != name {
        return Err(StoreError::InvalidModName(name.to_owned()));
    }
    if name.starts_with('.') || name.starts_with('-') {
        return Err(StoreError::InvalidModName(name.to_owned()));
    }
    Ok(name.to_owned())
}

/// Validate a mod-relative entry path. Traversal (`..`), absolute paths,
/// drive/stream separators, reserved Windows names and trailing dots/spaces
/// are rejected.
pub fn validate_mod_relative_path(raw: &str) -> Result<SafeRelativePath, StoreError> {
    SafeRelativePath::parse(raw).map_err(|error| StoreError::UnsafeEntry {
        path: raw.to_owned(),
        reason: error.to_string(),
    })
}

pub(super) struct SourceFile {
    pub(super) relative_path: String,
    pub(super) path: PathBuf,
    pub(super) size: u64,
}

pub(super) struct SourceTree {
    pub(super) files: Vec<SourceFile>,
    pub(super) dirs: Vec<String>,
}

pub(super) enum PendingPayload {
    Bytes(Vec<u8>),
    Copy(PathBuf),
}

pub(super) struct PendingWrite {
    pub(super) relative_path: String,
    pub(super) kind: ModFileKind,
    pub(super) payload: PendingPayload,
}

pub(super) struct Preflight {
    pub(super) plan: ModPlan,
    pub(super) writes: Vec<PendingWrite>,
    pub(super) dirs: Vec<String>,
}

fn validate_root(root: &Path) -> Result<(), StoreError> {
    if root.as_os_str().is_empty() || root.file_name().is_none() {
        return Err(StoreError::InvalidRoot(root.to_path_buf()));
    }
    if let Some(meta) = symlink_metadata_opt(root).map_err(|source| StoreError::Io {
        path: root.to_path_buf(),
        source,
    })? {
        if is_link_or_reparse(&meta) {
            let follows_to_dir = fs::metadata(root)
                .map(|target| target.is_dir())
                .unwrap_or(false);
            if !follows_to_dir {
                return Err(StoreError::RootNotDirectory(root.to_path_buf()));
            }
        } else if !meta.is_dir() {
            return Err(StoreError::RootNotDirectory(root.to_path_buf()));
        }
    }
    Ok(())
}

fn check_overlap(source: &Path, root: &Path, name: &str) -> Result<(), StoreError> {
    let source_canon = best_effort_canonical(source);
    let root_canon = best_effort_canonical(root);
    let target_canon = root_canon.join(name);
    if source_canon == target_canon
        || target_canon.starts_with(&source_canon)
        || source_canon.starts_with(&target_canon)
    {
        return Err(StoreError::SourceTargetOverlap {
            source_path: source.to_path_buf(),
            target_path: root.join(name),
        });
    }
    Ok(())
}

fn read_sorted_entries(dir: &Path) -> Result<Vec<(String, PathBuf)>, StoreError> {
    let mut entries = Vec::new();
    let read = fs::read_dir(dir).map_err(|source| StoreError::Io {
        path: dir.to_path_buf(),
        source,
    })?;
    for entry in read {
        let entry = entry.map_err(|source| StoreError::Io {
            path: dir.to_path_buf(),
            source,
        })?;
        let file_name = entry.file_name();
        let Some(name) = file_name.to_str() else {
            return Err(StoreError::UnsafeEntry {
                path: format!("{}/{}", dir.display(), file_name.to_string_lossy()),
                reason: "file name is not valid UTF-8".to_owned(),
            });
        };
        entries.push((name.to_owned(), entry.path()));
    }
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(entries)
}

pub(super) fn walk_source(root: &Path) -> Result<SourceTree, StoreError> {
    let mut files = Vec::new();
    let mut dirs = Vec::new();
    walk_source_dir(root, "", &mut files, &mut dirs)?;
    files.sort_by(|a, b| a.relative_path.cmp(&b.relative_path));
    dirs.sort();
    Ok(SourceTree { files, dirs })
}

fn walk_source_dir(
    dir: &Path,
    prefix: &str,
    files: &mut Vec<SourceFile>,
    dirs: &mut Vec<String>,
) -> Result<(), StoreError> {
    for (name, path) in read_sorted_entries(dir)? {
        let rel = if prefix.is_empty() {
            name.clone()
        } else {
            format!("{prefix}/{name}")
        };
        let safe = validate_mod_relative_path(&rel)?;
        let meta = fs::symlink_metadata(&path).map_err(|source| StoreError::Io {
            path: path.clone(),
            source,
        })?;
        if is_link_or_reparse(&meta) {
            return Err(StoreError::UnsafeEntry {
                path: rel,
                reason: "symbolic links and reparse points are not supported in mod sources"
                    .to_owned(),
            });
        }
        if meta.is_dir() {
            let normalized = safe.as_slash_string();
            dirs.push(normalized.clone());
            walk_source_dir(&path, &normalized, files, dirs)?;
        } else if meta.is_file() {
            files.push(SourceFile {
                relative_path: safe.as_slash_string(),
                path,
                size: meta.len(),
            });
        } else {
            return Err(StoreError::UnsafeEntry {
                path: rel,
                reason: "unsupported file type in mod source".to_owned(),
            });
        }
    }
    Ok(())
}
