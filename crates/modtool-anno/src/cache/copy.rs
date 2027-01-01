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
/// swallowed; symbolic links are not followed. `before_copy` gets every target.
pub fn copy_tree(
    source: &Path,
    target: &Path,
    force_model_copy: bool,
    before_copy: fn(&Path),
    diagnostics: &mut Vec<CacheDiagnostic>,
) -> CopyReport {
    let mut report = CopyReport::default();
    copy_all(
        source,
        target,
        force_model_copy,
        before_copy,
        &mut report,
        diagnostics,
    );
    report
}

fn copy_all(
    source: &Path,
    target: &Path,
    force: bool,
    before_copy: fn(&Path),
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
    entries.sort_by_cached_key(|entry| {
        modtool_core::files::windows_order_key(&entry.file_name().to_string_lossy())
    });
    for entry in entries {
        let path = entry.path();
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        let destination = target.join(entry.file_name());
        if file_type.is_dir() {
            copy_all(&path, &destination, force, before_copy, report, diagnostics);
        } else if file_type.is_file() {
            before_copy(&destination);
            if destination.exists() && !force {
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    thread_local! {
        static COPIED: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    }

    fn record(path: &Path) {
        COPIED.with(|copied| {
            copied
                .borrow_mut()
                .push(path.file_name().unwrap().to_string_lossy().into_owned());
        });
    }

    #[test]
    fn copy_tree_visits_entries_in_windows_folder_order() {
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("source");
        let target = temp.path().join("target");
        fs::create_dir_all(&source).unwrap();
        let names = [
            "-m.txt", "1.txt", "a.txt", "B1.txt", "b10.txt", "b9.txt", "k.txt", "_u.txt",
        ];
        for name in names {
            fs::write(source.join(name), name).unwrap();
        }
        let mut expected = names;
        expected.sort_by_cached_key(|name| modtool_core::files::windows_order_key(name));
        assert_eq!(expected, names, "test names are in Windows folder order");

        COPIED.with(|copied| copied.borrow_mut().clear());
        let mut diagnostics = Vec::new();
        let report = copy_tree(&source, &target, false, record, &mut diagnostics);
        assert_eq!(report.files_copied, names.len());
        let actual = COPIED.with(|copied| copied.borrow().clone());
        let expected: Vec<String> = names.iter().map(|name| (*name).to_owned()).collect();
        assert_eq!(actual, expected);
    }
}
