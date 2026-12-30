//! Installing a mod.

use super::*;

impl ModStore {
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
}

/// Compute the first free legacy backup path `-<name>.NNNN` in `root`.
pub fn next_backup_path(root: &Path, name: &str) -> Result<PathBuf, StoreError> {
    let name = validate_mod_name(name)?;
    first_free_backup_path(root, &name)
}

pub(super) fn first_free_backup_path(root: &Path, name: &str) -> Result<PathBuf, StoreError> {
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
