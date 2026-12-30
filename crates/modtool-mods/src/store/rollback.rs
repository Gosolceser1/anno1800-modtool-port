//! Undoing an installation.

use super::*;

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

impl ModStore {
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
