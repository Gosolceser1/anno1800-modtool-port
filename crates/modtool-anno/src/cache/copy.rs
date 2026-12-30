//! Copies of the files of a mod (`Copy`, `CopyAll`).

use super::*;

/// Counters returned by [`copy_tree`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct CopyReport {
    pub directories_created: usize,
    pub files_copied: usize,
    pub files_skipped_existing: usize,
    pub errors: usize,
}

/// Port of `Copy(sourceDirectory, targetDirectory, verbose, force)` and
/// `CopyAll` (lines 668-703).
///
/// The target directory is created. Existing files are skipped, except when
/// `force_model_copy` (`-f`) is set, in which case every level is overwritten.
/// Defect fix: the C# passed `force_model_copy` only to recursive calls, so
/// even with `-f` top-level model files were never replaced while nested ones
/// were. Failed copies are recorded as diagnostics instead of being silently
/// swallowed; symbolic links are not followed.
pub fn copy_tree(
    source: &Path,
    target: &Path,
    force_model_copy: bool,
    diagnostics: &mut Vec<CacheDiagnostic>,
) -> CopyReport {
    let mut report = CopyReport::default();
    copy_all(
        source,
        target,
        force_model_copy,
        force_model_copy,
        &mut report,
        diagnostics,
    );
    report
}

fn copy_all(
    source: &Path,
    target: &Path,
    force_files: bool,
    force_model_copy: bool,
    report: &mut CopyReport,
    diagnostics: &mut Vec<CacheDiagnostic>,
) {
    if let Err(error) = fs::create_dir_all(target) {
        report.errors += 1;
        diagnostics.push(CacheDiagnostic {
            level: DiagnosticLevel::Warning,
            code: "copy_directory_failed",
            message: format!("CopyAll: cannot create {}: {error}", target.display()),
            path: Some(target.to_path_buf()),
        });
        return;
    }
    report.directories_created += 1;
    let entries = match fs::read_dir(source) {
        Ok(entries) => entries,
        Err(error) => {
            report.errors += 1;
            diagnostics.push(CacheDiagnostic {
                level: DiagnosticLevel::Warning,
                code: "copy_source_unreadable",
                message: format!("CopyAll: cannot read {}: {error}", source.display()),
                path: Some(source.to_path_buf()),
            });
            return;
        }
    };
    let mut entries: Vec<_> = entries.flatten().collect();
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let path = entry.path();
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        let destination = target.join(entry.file_name());
        if file_type.is_dir() {
            copy_all(
                &path,
                &destination,
                force_model_copy,
                force_model_copy,
                report,
                diagnostics,
            );
        } else if file_type.is_file() {
            if destination.exists() && !force_files {
                report.files_skipped_existing += 1;
                continue;
            }
            match fs::copy(&path, &destination) {
                Ok(_) => report.files_copied += 1,
                Err(error) => {
                    report.errors += 1;
                    diagnostics.push(CacheDiagnostic {
                        level: DiagnosticLevel::Warning,
                        code: "copy_file_failed",
                        message: format!(
                            "CopyAll: cannot copy {} to {}: {error}",
                            path.display(),
                            destination.display()
                        ),
                        path: Some(destination.clone()),
                    });
                }
            }
        } else {
            diagnostics.push(CacheDiagnostic {
                level: DiagnosticLevel::Info,
                code: "copy_symlink_skipped",
                message: format!("CopyAll: symbolic link {} skipped", path.display()),
                path: Some(path.clone()),
            });
        }
    }
}
