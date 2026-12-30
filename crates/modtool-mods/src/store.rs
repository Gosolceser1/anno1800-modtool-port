//! Safe mod-folder install lifecycle.
//!
//! Recovered legacy behavior:
//!
//! * `AUTOINSTALL` (5.5 lines 54376–54393) copies `new_mods\<sorter><name>`
//!   to `<game>\mods\<sorter><name>`, optionally calling `MODBACKUP` first and
//!   otherwise deleting the existing target (`DirRemove` + `DirCopy`).
//! * `MODBACKUP` (5.5 lines 54366–54375) renames the existing target to
//!   `-<name>.NNNN` using the first free four-digit slot starting at `0001`.
//! * `FIXMODTAGS` (5.5 lines 43360–43410) ensures generated tags with more
//!   than two lines get a `<!-- ModTool <tag line 2> -->` comment in
//!   `assets.xml`.
//!
//! This store keeps those names and artifacts but makes installation
//! transactional:
//!
//! 1. **Preflight** (also exposed as [`ModStore::plan`]) walks the source
//!    folder read-only, rejects traversal/unsafe relative paths, symbolic
//!    links and reparse points, requires `data/config/export/main/asset/assets.xml`
//!    and validates it as ModOps. Nothing is written.
//! 2. **Staging** copies the final tree (including generated metadata and the
//!    optional `FIXMODTAGS` comment) into a hidden staging directory inside
//!    the destination root, then verifies every staged file's SHA-256 against
//!    the plan.
//! 3. **Commit** renames the staging directory into place. `Backup` moves the
//!    existing target to `-<name>.NNNN` first and restores it if the swap
//!    fails; `Replace` moves the old target to a hidden stash, restores it on
//!    failure and deletes it only after the new target is in place. `Error`
//!    (default) and `Skip` never touch an existing target.
//! 4. **[`ModStore::rollback`]** undoes a successful install using the
//!    returned [`InstallOutcome`] (or its journal JSON): `Backup` restores the
//!    previous folder, a fresh install removes the installed folder.
//!
//! No path outside the caller-chosen destination root and the read-only
//! source folder is touched, and no unrelated folder is ever deleted.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use modtool_core::path::SafeRelativePath;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::fsutil::{
    TempDirGuard, best_effort_canonical, is_link_or_reparse, remove_path, sha256_bytes,
    sha256_file, symlink_metadata_opt, unique_child_path,
};
use crate::guid::Guid;
use crate::metadata::{MetadataError, ModMetadata};
use crate::modinfo::{MODINFO_FILE, ModInfo, ModInfoError};
use crate::modops::{ModOpsDocument, ModOpsIssue, summarize_issues};
use crate::{ASSETS_XML_RELATIVE_PATH, MODTOOL_DESC_FILE, MODTOOL_TAG_FILE};

/// First legacy backup slot (`-<name>.0001`).
pub const BACKUP_SLOT_MIN: u32 = 1;
/// Last four-digit legacy backup slot (`-<name>.9999`).
pub const BACKUP_SLOT_MAX: u32 = 9999;

/// What to do when the destination folder already exists.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CollisionPolicy {
    /// Fail with [`StoreError::TargetExists`] and touch nothing (default).
    #[default]
    Error,
    /// Move the existing folder to `-<name>.NNNN` (first free slot,
    /// `MODBACKUP`) and install; the backup is kept for rollback/manual
    /// recovery.
    Backup,
    /// Replace the existing folder (legacy `AUTOINSTALL` without backup). The
    /// old contents are moved aside during the swap and deleted only after the
    /// new folder is in place; rollback of a `Replace` install removes the new
    /// folder (the previous contents are not retained).
    Replace,
    /// Leave an existing target untouched and report [`InstallAction::Skip`].
    Skip,
}

/// Resolved action of an install (also used as the dry-run preview action).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InstallAction {
    /// Target did not exist; a new folder is installed.
    Install,
    /// Target existed and was replaced without a retained backup.
    Replace,
    /// Target existed and was moved to `-<name>.NNNN` before installing.
    Backup,
    /// Target existed and the `Skip` policy left it untouched.
    Skip,
}

/// Kind of a file that is/will be part of the installed mod.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModFileKind {
    AssetsXml,
    Resource,
    ModToolTag,
    ModToolDesc,
    ModInfo,
}

/// One file in a plan or an installed mod, with size and SHA-256.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModFile {
    /// Mod-relative path with `/` separators.
    pub relative_path: String,
    pub size: u64,
    /// Lowercase hex SHA-256 of the final file content.
    pub sha256: String,
    pub kind: ModFileKind,
}

/// Request for [`ModStore::plan`] / [`ModStore::install`].
#[derive(Debug, Clone)]
pub struct InstallRequest {
    /// Source mod folder (a legacy mod folder or compiler output).
    pub source: PathBuf,
    /// Destination folder name under the store root. Defaults to the source
    /// folder's name. Must be a single safe path component that does not start
    /// with `.` or `-`.
    pub name: Option<String>,
    pub collision: CollisionPolicy,
    /// When supplied, `modtool.tag` (and `modtool.desc` when a description is
    /// given) are generated, and the `FIXMODTAGS` comment is inserted into the
    /// installed `assets.xml` if missing. When `None`, the source's own
    /// metadata files are copied unchanged.
    pub metadata: Option<ModMetadata>,
    /// Updated Anno Mod Loader metadata written as `modinfo.json` at the mod
    /// root (Anno 1800). When supplied, a `modinfo.json` in the source folder
    /// is replaced by this generated file.
    pub modinfo: Option<ModInfo>,
    /// When `true`, [`ModStore::install`] performs the full preflight and
    /// returns the plan as an [`InstallOutcome`] with `dry_run: true` without
    /// creating any directory or file. Because the preflight is identical to a
    /// real install, collision errors (`CollisionPolicy::Error` with an
    /// existing target), invalid `assets.xml` and unsafe entries are reported
    /// the same way; use `Backup`, `Replace` or `Skip` to preview a collision.
    pub dry_run: bool,
}

impl InstallRequest {
    pub fn new(source: impl Into<PathBuf>) -> Self {
        Self {
            source: source.into(),
            name: None,
            collision: CollisionPolicy::Error,
            metadata: None,
            modinfo: None,
            dry_run: false,
        }
    }

    pub fn with_name(mut self, name: impl Into<String>) -> Self {
        self.name = Some(name.into());
        self
    }

    pub fn with_modinfo(mut self, modinfo: ModInfo) -> Self {
        self.modinfo = Some(modinfo);
        self
    }

    pub fn with_collision(mut self, collision: CollisionPolicy) -> Self {
        self.collision = collision;
        self
    }

    pub fn with_metadata(mut self, metadata: ModMetadata) -> Self {
        self.metadata = Some(metadata);
        self
    }

    /// Mark the request as a dry run.
    pub fn dry_run(mut self) -> Self {
        self.dry_run = true;
        self
    }
}

/// Complete, read-only description of what an install will do.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModPlan {
    pub root: PathBuf,
    pub source: PathBuf,
    pub name: String,
    pub target: PathBuf,
    pub action: InstallAction,
    /// First free `-<name>.NNNN` slot, set only for [`InstallAction::Backup`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backup_path: Option<PathBuf>,
    /// Files that would be installed, sorted by relative path, with SHA-256
    /// (still listed for a `Skip` or dry-run preview).
    pub files: Vec<ModFile>,
    /// Empty directories that will be preserved (sorted relative paths).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub directories: Vec<String>,
    pub metadata: Option<ModMetadata>,
    /// Generated `modtool.tag` content (when metadata was supplied).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tag_contents: Option<String>,
    /// `modtool.desc` content that will be written (when supplied).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub desc_contents: Option<String>,
    /// Generated Anno Mod Loader metadata (when supplied).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modinfo: Option<ModInfo>,
    /// Generated `modinfo.json` content that will be written (when supplied).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modinfo_contents: Option<String>,
    /// `true` when the `<!-- ModTool <type> -->` comment was inserted into
    /// `assets.xml` (generated metadata only).
    #[serde(default)]
    pub modtool_comment_inserted: bool,
    /// `//Standard/GUID` values of the mod, in document order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub guids_used: Vec<Guid>,
    /// Non-blocking ModOps validation warnings from `assets.xml`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub xml_warnings: Vec<ModOpsIssue>,
}

/// Result of a real (or dry-run) install. Serializable so a caller can persist
/// a rollback journal with [`InstallOutcome::journal_json`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstallOutcome {
    pub action: InstallAction,
    pub dry_run: bool,
    pub root: PathBuf,
    pub source: PathBuf,
    pub name: String,
    pub target: PathBuf,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backup_path: Option<PathBuf>,
    /// Installed files for a real install; empty for a real `Skip`; the
    /// planned files for a dry run.
    pub files: Vec<ModFile>,
    pub metadata: Option<ModMetadata>,
    /// Generated Anno Mod Loader metadata written as `modinfo.json`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modinfo: Option<ModInfo>,
    #[serde(default)]
    pub modtool_comment_inserted: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub xml_warnings: Vec<ModOpsIssue>,
    /// Hidden recovery folders that could not be deleted after the install
    /// succeeded (normally empty).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub leftover_paths: Vec<PathBuf>,
}

impl InstallOutcome {
    /// Serialize this outcome as a pretty-printed rollback journal.
    pub fn journal_json(&self) -> Result<String, StoreError> {
        serde_json::to_string_pretty(self).map_err(|error| StoreError::Journal(error.to_string()))
    }

    /// Parse a rollback journal produced by [`InstallOutcome::journal_json`].
    pub fn from_journal_json(json: &str) -> Result<Self, StoreError> {
        serde_json::from_str(json).map_err(|error| StoreError::Journal(error.to_string()))
    }
}

/// What [`ModStore::rollback`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RollbackAction {
    /// A fresh install was removed (no previous folder existed).
    RemovedInstalled,
    /// The previous folder stored at `-<name>.NNNN` was restored to the target.
    RestoredBackup,
}

/// Result of [`ModStore::rollback`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RollbackOutcome {
    pub action: RollbackAction,
    pub target: PathBuf,
    /// Backup folder that was consumed by a `RestoredBackup` rollback.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backup_path: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub leftover_paths: Vec<PathBuf>,
}

/// Errors from planning, installing or rolling back a mod.
#[derive(Debug, Error)]
pub enum StoreError {
    #[error("I/O error at {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error(transparent)]
    Metadata(#[from] MetadataError),
    #[error(transparent)]
    ModInfo(#[from] ModInfoError),
    #[error("invalid destination root: {0:?}")]
    InvalidRoot(PathBuf),
    #[error("destination root is not a directory: {0}")]
    RootNotDirectory(PathBuf),
    #[error("source mod folder does not exist: {0}")]
    SourceMissing(PathBuf),
    #[error("source mod path is not a directory: {0}")]
    SourceNotDirectory(PathBuf),
    #[error("mod name {0:?} is not a safe single folder name")]
    InvalidModName(String),
    #[error("source mod folder is missing required file {0}")]
    MissingAssetsXml(PathBuf),
    #[error("unsafe path in mod source: {path:?}: {reason}")]
    UnsafeEntry { path: String, reason: String },
    #[error("mod assets.xml is not a valid ModOps document: {}", summarize_issues(.0))]
    InvalidAssetsXml(Vec<ModOpsIssue>),
    #[error("target already exists: {0}")]
    TargetExists(PathBuf),
    #[error("target exists and is a symbolic link or reparse point: {0}")]
    TargetUnsafe(PathBuf),
    #[error("mod source and install target overlap: source={source_path}, target={target_path}")]
    SourceTargetOverlap {
        source_path: PathBuf,
        target_path: PathBuf,
    },
    #[error("no free backup slot -<name>.0001..=9999 for {0}")]
    BackupSlotsExhausted(PathBuf),
    #[error("staged data did not match the plan: {0}")]
    StagingMismatch(String),
    #[error(
        "install failed and the previous target could not be restored; recovery data is at {backup}: {reason}"
    )]
    RollbackFailed {
        target: PathBuf,
        backup: PathBuf,
        reason: String,
    },
    #[error(
        "new mod could not be moved into place and the previous target could not be restored; recovery data is at {stash}"
    )]
    SwapFailed { target: PathBuf, stash: PathBuf },
    #[error("install outcome does not belong to this store or is malformed: {0}")]
    InvalidOutcome(String),
    #[error("nothing to roll back: {0}")]
    NothingToRollback(String),
    #[error("invalid journal JSON: {0}")]
    Journal(String),
    #[cfg(test)]
    #[error("injected test failure at point {0}")]
    InjectedFailure(u8),
}

/// A destination root (`<game>/mods` or any explicit directory) that installs
/// legacy mod folders safely.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModStore {
    root: PathBuf,
}

impl ModStore {
    /// Create a store rooted at an explicit destination directory. The root
    /// itself is not created until an install actually writes something (a
    /// dry run or a plan never creates it).
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Validate and describe an install without writing anything.
    ///
    /// With [`CollisionPolicy::Error`] (the default) an existing target is an
    /// error, exactly as it would be for [`ModStore::install`]; use
    /// [`CollisionPolicy::Backup`], [`CollisionPolicy::Replace`] or
    /// [`CollisionPolicy::Skip`] to obtain a plan for a colliding target.
    pub fn plan(&self, request: &InstallRequest) -> Result<ModPlan, StoreError> {
        Ok(self.preflight(request)?.plan)
    }

    /// Preflight, stage, verify and commit an install (or return the dry-run
    /// preview when [`InstallRequest::dry_run`] is set).
    pub fn install(&self, request: &InstallRequest) -> Result<InstallOutcome, StoreError> {
        let preflight = self.preflight(request)?;
        let plan = preflight.plan;
        if request.dry_run {
            return Ok(InstallOutcome {
                action: plan.action,
                dry_run: true,
                root: plan.root,
                source: plan.source,
                name: plan.name,
                target: plan.target,
                backup_path: plan.backup_path,
                files: plan.files,
                metadata: plan.metadata,
                modinfo: plan.modinfo,
                modtool_comment_inserted: plan.modtool_comment_inserted,
                xml_warnings: plan.xml_warnings,
                leftover_paths: Vec::new(),
            });
        }
        if plan.action == InstallAction::Skip {
            return Ok(InstallOutcome {
                action: plan.action,
                dry_run: false,
                root: plan.root,
                source: plan.source,
                name: plan.name,
                target: plan.target,
                backup_path: None,
                files: Vec::new(),
                metadata: plan.metadata,
                modinfo: plan.modinfo,
                modtool_comment_inserted: false,
                xml_warnings: plan.xml_warnings,
                leftover_paths: Vec::new(),
            });
        }

        // Ensure the destination root exists, then stage inside it so that the
        // final rename stays on one volume.
        fs::create_dir_all(&plan.root).map_err(|source| StoreError::Io {
            path: plan.root.clone(),
            source,
        })?;
        let mut guard = TempDirGuard::create(&plan.root, ".modtool-stage").map_err(|source| {
            StoreError::Io {
                path: plan.root.clone(),
                source,
            }
        })?;
        let staging = guard.path().to_path_buf();

        for dir in &preflight.dirs {
            let safe = validate_mod_relative_path(dir)?;
            let dest = staging.join(safe.as_path());
            fs::create_dir_all(&dest).map_err(|source| StoreError::Io {
                path: dest.clone(),
                source,
            })?;
        }
        for (index, write) in preflight.writes.iter().enumerate() {
            let safe = validate_mod_relative_path(&write.relative_path)?;
            let dest = staging.join(safe.as_path());
            if let Some(parent) = dest.parent() {
                fs::create_dir_all(parent).map_err(|source| StoreError::Io {
                    path: parent.to_path_buf(),
                    source,
                })?;
            }
            match &write.payload {
                PendingPayload::Bytes(bytes) => {
                    fs::write(&dest, bytes).map_err(|source| StoreError::Io {
                        path: dest.clone(),
                        source,
                    })?;
                }
                PendingPayload::Copy(source_path) => {
                    fs::copy(source_path, &dest).map_err(|error| StoreError::Io {
                        path: source_path.clone(),
                        source: error,
                    })?;
                }
            }
            if index == 0 {
                // Test hook (point 4): fail after the first staged file was
                // written, while the target is still untouched.
                injected_failure(4)?;
            }
        }
        verify_staging(&staging, &plan)?;
        injected_failure(1)?;

        let mut leftover_paths = Vec::new();
        let actual_backup: Option<PathBuf> = match plan.action {
            InstallAction::Install => {
                if symlink_metadata_opt(&plan.target)
                    .map_err(|source| StoreError::Io {
                        path: plan.target.clone(),
                        source,
                    })?
                    .is_some()
                {
                    return Err(StoreError::TargetExists(plan.target.clone()));
                }
                fs::rename(guard.path(), &plan.target).map_err(|source| StoreError::Io {
                    path: plan.target.clone(),
                    source,
                })?;
                guard.disarm();
                None
            }
            InstallAction::Backup => {
                // Recompute at commit time so a concurrently created backup
                // folder cannot be overwritten.
                let backup = first_free_backup_path(&plan.root, &plan.name)?;
                fs::rename(&plan.target, &backup).map_err(|source| StoreError::Io {
                    path: plan.target.clone(),
                    source,
                })?;
                if let Err(error) = injected_failure(2) {
                    if let Err(restore_error) = fs::rename(&backup, &plan.target) {
                        return Err(StoreError::RollbackFailed {
                            target: plan.target.clone(),
                            backup,
                            reason: restore_error.to_string(),
                        });
                    }
                    return Err(error);
                }
                match fs::rename(guard.path(), &plan.target) {
                    Ok(()) => {
                        guard.disarm();
                    }
                    Err(error) => {
                        return match fs::rename(&backup, &plan.target) {
                            Ok(()) => Err(StoreError::Io {
                                path: plan.target.clone(),
                                source: error,
                            }),
                            Err(restore_error) => Err(StoreError::RollbackFailed {
                                target: plan.target.clone(),
                                backup,
                                reason: restore_error.to_string(),
                            }),
                        };
                    }
                }
                Some(backup)
            }
            InstallAction::Replace => {
                let stash = unique_child_path(&plan.root, ".modtool-old");
                fs::rename(&plan.target, &stash).map_err(|source| StoreError::Io {
                    path: plan.target.clone(),
                    source,
                })?;
                if let Err(error) = injected_failure(3) {
                    if fs::rename(&stash, &plan.target).is_err() {
                        return Err(StoreError::SwapFailed {
                            target: plan.target.clone(),
                            stash,
                        });
                    }
                    return Err(error);
                }
                match fs::rename(guard.path(), &plan.target) {
                    Ok(()) => {
                        guard.disarm();
                    }
                    Err(error) => {
                        if fs::rename(&stash, &plan.target).is_err() {
                            return Err(StoreError::SwapFailed {
                                target: plan.target.clone(),
                                stash,
                            });
                        }
                        return Err(StoreError::Io {
                            path: plan.target.clone(),
                            source: error,
                        });
                    }
                }
                if remove_path(&stash).is_err() {
                    leftover_paths.push(stash);
                }
                None
            }
            InstallAction::Skip => unreachable!("skip is handled before staging"),
        };

        Ok(InstallOutcome {
            action: plan.action,
            dry_run: false,
            root: plan.root,
            source: plan.source,
            name: plan.name,
            target: plan.target,
            backup_path: actual_backup,
            files: plan.files,
            metadata: plan.metadata,
            modinfo: plan.modinfo,
            modtool_comment_inserted: plan.modtool_comment_inserted,
            xml_warnings: plan.xml_warnings,
            leftover_paths,
        })
    }

    /// Undo a successful install described by `outcome`.
    ///
    /// * `Backup` outcomes restore `-<name>.NNNN` to the target and remove the
    ///   installed folder.
    /// * `Install` outcomes remove the installed folder (there was no previous
    ///   target).
    /// * `Replace` outcomes remove the installed folder; the previous contents
    ///   were intentionally not retained (use [`CollisionPolicy::Backup`] when
    ///   a restore point is required).
    ///
    /// The outcome is validated against this store's root, the mod name and
    /// the legacy backup naming pattern before anything is touched, so a
    /// forged or stale journal cannot delete unrelated paths.
    pub fn rollback(&self, outcome: &InstallOutcome) -> Result<RollbackOutcome, StoreError> {
        if outcome.dry_run || outcome.action == InstallAction::Skip {
            return Err(StoreError::NothingToRollback(
                "outcome is a dry-run or skipped install".to_owned(),
            ));
        }
        let root_matches = outcome.root == self.root
            || best_effort_canonical(&outcome.root) == best_effort_canonical(&self.root);
        if !root_matches {
            return Err(StoreError::InvalidOutcome(format!(
                "outcome root {} does not match store root {}",
                outcome.root.display(),
                self.root.display()
            )));
        }
        let name = validate_mod_name(&outcome.name).map_err(|_| {
            StoreError::InvalidOutcome(format!("invalid mod name {:?}", outcome.name))
        })?;
        let target = self.root.join(&name);
        let target_matches = outcome.target == target
            || best_effort_canonical(&outcome.target) == best_effort_canonical(&target);
        if !target_matches {
            return Err(StoreError::InvalidOutcome(format!(
                "outcome target {} does not match {}",
                outcome.target.display(),
                target.display()
            )));
        }
        let backup = match &outcome.backup_path {
            Some(backup) => {
                if outcome.action != InstallAction::Backup {
                    return Err(StoreError::InvalidOutcome(
                        "backup path recorded for a non-backup action".to_owned(),
                    ));
                }
                validate_backup_path(&self.root, &name, backup)?;
                Some(backup.clone())
            }
            None => {
                if outcome.action == InstallAction::Backup {
                    return Err(StoreError::InvalidOutcome(
                        "backup action has no backup path".to_owned(),
                    ));
                }
                None
            }
        };

        match symlink_metadata_opt(&target).map_err(|source| StoreError::Io {
            path: target.clone(),
            source,
        })? {
            None => {
                return Err(StoreError::NothingToRollback(format!(
                    "installed target {} no longer exists",
                    target.display()
                )));
            }
            Some(meta) if is_link_or_reparse(&meta) => {
                return Err(StoreError::InvalidOutcome(format!(
                    "installed target {} is a symbolic link or reparse point; refusing to roll back",
                    target.display()
                )));
            }
            Some(_) => {}
        }
        if let Some(backup) = &backup {
            match symlink_metadata_opt(backup).map_err(|source| StoreError::Io {
                path: backup.clone(),
                source,
            })? {
                None => {
                    return Err(StoreError::NothingToRollback(format!(
                        "backup {} is missing",
                        backup.display()
                    )));
                }
                Some(meta) if is_link_or_reparse(&meta) => {
                    return Err(StoreError::InvalidOutcome(format!(
                        "backup {} is a symbolic link or reparse point; refusing to restore",
                        backup.display()
                    )));
                }
                Some(_) => {}
            }
        }

        let trash = unique_child_path(&self.root, ".modtool-rollback");
        fs::rename(&target, &trash).map_err(|source| StoreError::Io {
            path: target.clone(),
            source,
        })?;
        let mut leftover_paths = Vec::new();
        match &backup {
            Some(backup) => match fs::rename(backup, &target) {
                Ok(()) => {
                    if remove_path(&trash).is_err() {
                        leftover_paths.push(trash);
                    }
                    Ok(RollbackOutcome {
                        action: RollbackAction::RestoredBackup,
                        target,
                        backup_path: Some(backup.clone()),
                        leftover_paths,
                    })
                }
                Err(error) => {
                    if fs::rename(&trash, &target).is_err() {
                        return Err(StoreError::RollbackFailed {
                            target,
                            backup: backup.clone(),
                            reason: error.to_string(),
                        });
                    }
                    Err(StoreError::Io {
                        path: backup.clone(),
                        source: error,
                    })
                }
            },
            None => {
                if remove_path(&trash).is_err() {
                    leftover_paths.push(trash);
                }
                Ok(RollbackOutcome {
                    action: RollbackAction::RemovedInstalled,
                    target,
                    backup_path: None,
                    leftover_paths,
                })
            }
        }
    }

    /// Parse a persisted journal and perform [`ModStore::rollback`].
    pub fn rollback_from_journal(&self, json: &str) -> Result<RollbackOutcome, StoreError> {
        let outcome = InstallOutcome::from_journal_json(json)?;
        self.rollback(&outcome)
    }

    // -- Internals ----------------------------------------------------------

    fn preflight(&self, request: &InstallRequest) -> Result<Preflight, StoreError> {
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

/// Compute the first free legacy backup path `-<name>.NNNN` in `root`.
pub fn next_backup_path(root: &Path, name: &str) -> Result<PathBuf, StoreError> {
    let name = validate_mod_name(name)?;
    first_free_backup_path(root, &name)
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

// ---------------------------------------------------------------------------
// Internals
// ---------------------------------------------------------------------------

struct SourceFile {
    relative_path: String,
    path: PathBuf,
    size: u64,
}

struct SourceTree {
    files: Vec<SourceFile>,
    dirs: Vec<String>,
}

enum PendingPayload {
    Bytes(Vec<u8>),
    Copy(PathBuf),
}

struct PendingWrite {
    relative_path: String,
    kind: ModFileKind,
    payload: PendingPayload,
}

struct Preflight {
    plan: ModPlan,
    writes: Vec<PendingWrite>,
    dirs: Vec<String>,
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

fn walk_source(root: &Path) -> Result<SourceTree, StoreError> {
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

fn first_free_backup_path(root: &Path, name: &str) -> Result<PathBuf, StoreError> {
    for slot in BACKUP_SLOT_MIN..=BACKUP_SLOT_MAX {
        let candidate = root.join(format!("-{name}.{slot:04}"));
        if symlink_metadata_opt(&candidate)
            .map_err(|source| StoreError::Io {
                path: candidate.clone(),
                source,
            })?
            .is_none()
        {
            return Ok(candidate);
        }
    }
    Err(StoreError::BackupSlotsExhausted(root.join(name)))
}

fn validate_backup_path(root: &Path, name: &str, backup: &Path) -> Result<(), StoreError> {
    let invalid = || {
        StoreError::InvalidOutcome(format!(
            "backup path {} is not a legacy -{name}.NNNN slot directly under the destination root",
            backup.display()
        ))
    };
    let parent_matches = backup.parent() == Some(root)
        || backup
            .parent()
            .is_some_and(|parent| best_effort_canonical(parent) == best_effort_canonical(root));
    if !parent_matches {
        return Err(invalid());
    }
    let Some(file_name) = backup.file_name().and_then(|file_name| file_name.to_str()) else {
        return Err(invalid());
    };
    let prefix = format!("-{name}.");
    let Some(slot) = file_name.strip_prefix(&prefix) else {
        return Err(invalid());
    };
    let valid_slot =
        slot.len() == 4 && slot.bytes().all(|byte| byte.is_ascii_digit()) && slot != "0000";
    if !valid_slot {
        return Err(invalid());
    }
    Ok(())
}

fn verify_staging(staging: &Path, plan: &ModPlan) -> Result<(), StoreError> {
    let tree = walk_source(staging)?;
    let actual: Vec<(String, u64)> = tree
        .files
        .iter()
        .map(|file| (file.relative_path.clone(), file.size))
        .collect();
    let expected: Vec<(String, u64)> = plan
        .files
        .iter()
        .map(|file| (file.relative_path.clone(), file.size))
        .collect();
    if actual != expected {
        return Err(StoreError::StagingMismatch(format!(
            "staged file list differs from the plan: expected {} file(s), found {}",
            expected.len(),
            actual.len()
        )));
    }
    for file in &tree.files {
        let (size, sha256) = sha256_file(&file.path).map_err(|source| StoreError::Io {
            path: file.path.clone(),
            source,
        })?;
        let planned = plan
            .files
            .iter()
            .find(|planned| planned.relative_path == file.relative_path)
            .ok_or_else(|| {
                StoreError::StagingMismatch(format!(
                    "unexpected staged file {}",
                    file.relative_path
                ))
            })?;
        if size != planned.size || sha256 != planned.sha256 {
            return Err(StoreError::StagingMismatch(format!(
                "staged file {} does not match its planned checksum",
                file.relative_path
            )));
        }
    }
    Ok(())
}

#[cfg(test)]
pub(crate) mod testing {
    use std::cell::Cell;

    // Failpoints are test-only fault injection for the current install call.
    // Keep them thread-local: other tests running in parallel must not consume
    // a failpoint armed by a different test.
    thread_local! {
        static FAILPOINT: Cell<u8> = const { Cell::new(0) };
    }

    pub(crate) fn set_failpoint(point: u8) {
        FAILPOINT.with(|state| state.set(point));
    }

    pub(crate) fn clear_failpoint() {
        FAILPOINT.with(|state| state.set(0));
    }

    pub(crate) fn take_failpoint(point: u8) -> bool {
        FAILPOINT.with(|state| {
            if state.get() == point {
                state.set(0);
                true
            } else {
                false
            }
        })
    }
}

fn injected_failure(point: u8) -> Result<(), StoreError> {
    #[cfg(test)]
    if testing::take_failpoint(point) {
        return Err(StoreError::InjectedFailure(point));
    }
    let _ = point;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use tempfile::tempdir;

    use super::*;

    static FAILPOINT_LOCK: Mutex<()> = Mutex::new(());

    struct FailpointGuard {
        _lock: std::sync::MutexGuard<'static, ()>,
    }

    impl FailpointGuard {
        fn arm(point: u8) -> Self {
            let lock = FAILPOINT_LOCK
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            testing::set_failpoint(point);
            Self { _lock: lock }
        }
    }

    impl Drop for FailpointGuard {
        fn drop(&mut self) {
            testing::clear_failpoint();
        }
    }

    fn write_file(path: &Path, bytes: &[u8]) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(path, bytes).unwrap();
    }

    fn make_mod(dir: &Path, guid: &str, variant: &str) -> PathBuf {
        let assets = format!(
            "<?xml version=\"1.0\"?>\n<ModOps>\n  <ModOp GUID=\"{guid}\" Type=\"Replace\" Path=\"/\"><Asset><Template>Product</Template><Values><Standard><GUID>{guid}</GUID><Name>{variant}</Name></Standard></Values></Asset></ModOp>\n</ModOps>\n"
        );
        write_file(&dir.join(ASSETS_XML_RELATIVE_PATH), assets.as_bytes());
        write_file(&dir.join(format!("data/{variant}.txt")), variant.as_bytes());
        dir.to_path_buf()
    }

    fn names_in(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(dir)
            .map(|read| {
                read.map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default();
        names.sort();
        names
    }

    fn snapshot_tree(root: &Path) -> Vec<(String, Vec<u8>)> {
        fn walk(dir: &Path, prefix: &str, out: &mut Vec<(String, Vec<u8>)>) {
            let mut entries: Vec<_> = fs::read_dir(dir)
                .unwrap()
                .map(|entry| entry.unwrap())
                .collect();
            entries.sort_by_key(|entry| entry.file_name());
            for entry in entries {
                let name = entry.file_name().to_string_lossy().into_owned();
                let rel = if prefix.is_empty() {
                    name
                } else {
                    format!("{prefix}/{name}")
                };
                let path = entry.path();
                if path.is_dir() {
                    walk(&path, &rel, out);
                } else {
                    out.push((rel, fs::read(&path).unwrap()));
                }
            }
        }
        let mut out = Vec::new();
        if root.exists() {
            walk(root, "", &mut out);
        }
        out
    }

    fn hidden_entries(dir: &Path) -> Vec<String> {
        names_in(dir)
            .into_iter()
            .filter(|name| name.starts_with('.'))
            .collect()
    }

    #[test]
    fn failpoints_during_staging_or_before_commit_leave_target_intact() {
        // Point 4 fails after the first staged write; point 1 after staging
        // is verified, before the target is touched.
        for point in [4u8, 1u8] {
            let temp = tempdir().unwrap();
            let root = temp.path().join("mods");
            let store = ModStore::new(&root);
            let source_v1 = make_mod(&temp.path().join("build/MyMod"), "1400000001", "V1");
            let source_v2 = make_mod(&temp.path().join("build2/MyMod"), "1400000002", "V2");
            store.install(&InstallRequest::new(&source_v1)).unwrap();
            let old_snapshot = snapshot_tree(&root.join("MyMod"));
            let _guard = FailpointGuard::arm(point);

            let error = store
                .install(&InstallRequest::new(&source_v2).with_collision(CollisionPolicy::Backup))
                .unwrap_err();
            assert!(
                matches!(error, StoreError::InjectedFailure(found) if found == point),
                "point {point}: {error:?}"
            );
            // Target untouched, no backup created, no staging left behind.
            assert_eq!(snapshot_tree(&root.join("MyMod")), old_snapshot);
            assert_eq!(names_in(&root), vec!["MyMod".to_owned()]);
            assert!(hidden_entries(&root).is_empty());
            assert!(!root.join("-MyMod.0001").exists());
        }
    }

    #[test]
    fn failpoint_after_backup_move_restores_the_previous_target() {
        let _guard = FailpointGuard::arm(2);
        let temp = tempdir().unwrap();
        let root = temp.path().join("mods");
        let store = ModStore::new(&root);
        let source_v1 = make_mod(&temp.path().join("build/MyMod"), "1400000001", "V1");
        let source_v2 = make_mod(&temp.path().join("build2/MyMod"), "1400000002", "V2");
        store.install(&InstallRequest::new(&source_v1)).unwrap();
        let old_snapshot = snapshot_tree(&root.join("MyMod"));

        let error = store
            .install(&InstallRequest::new(&source_v2).with_collision(CollisionPolicy::Backup))
            .unwrap_err();
        assert!(matches!(error, StoreError::InjectedFailure(2)), "{error:?}");
        // The target was moved to -MyMod.0001 and then restored; staging was
        // removed by its guard.
        assert_eq!(snapshot_tree(&root.join("MyMod")), old_snapshot);
        assert_eq!(names_in(&root), vec!["MyMod".to_owned()]);
        assert!(hidden_entries(&root).is_empty());
    }

    #[test]
    fn failpoint_after_replace_stash_restores_the_previous_target() {
        let _guard = FailpointGuard::arm(3);
        let temp = tempdir().unwrap();
        let root = temp.path().join("mods");
        let store = ModStore::new(&root);
        let source_v1 = make_mod(&temp.path().join("build/MyMod"), "1400000001", "V1");
        let source_v2 = make_mod(&temp.path().join("build2/MyMod"), "1400000002", "V2");
        store.install(&InstallRequest::new(&source_v1)).unwrap();
        let old_snapshot = snapshot_tree(&root.join("MyMod"));

        let error = store
            .install(&InstallRequest::new(&source_v2).with_collision(CollisionPolicy::Replace))
            .unwrap_err();
        assert!(matches!(error, StoreError::InjectedFailure(3)), "{error:?}");
        assert_eq!(snapshot_tree(&root.join("MyMod")), old_snapshot);
        assert_eq!(names_in(&root), vec!["MyMod".to_owned()]);
        assert!(hidden_entries(&root).is_empty());
    }

    #[test]
    fn failpoint_during_fresh_install_leaves_no_target_or_staging() {
        let _guard = FailpointGuard::arm(1);
        let temp = tempdir().unwrap();
        let root = temp.path().join("mods");
        let store = ModStore::new(&root);
        let source = make_mod(&temp.path().join("build/Fresh"), "1400000001", "V1");
        let error = store.install(&InstallRequest::new(&source)).unwrap_err();
        assert!(matches!(error, StoreError::InjectedFailure(1)), "{error:?}");
        // The root may have been created, but it is empty: no target and no
        // hidden staging directory remain.
        assert!(hidden_entries(&root).is_empty());
        assert!(names_in(&root).is_empty());
        assert!(!root.join("Fresh").exists());
    }
}
