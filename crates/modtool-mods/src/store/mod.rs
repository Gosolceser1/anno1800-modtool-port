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

mod install;
mod plan;
mod rollback;

pub use install::*;
pub use plan::*;
pub use rollback::*;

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

impl From<modtool_core::files::SortedDirError> for StoreError {
    fn from(error: modtool_core::files::SortedDirError) -> Self {
        match error {
            modtool_core::files::SortedDirError::Io { path, source } => Self::Io { path, source },
            modtool_core::files::SortedDirError::InvalidName { path } => Self::UnsafeEntry {
                path,
                reason: "file name is not valid UTF-8".to_owned(),
            },
        }
    }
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
