//! Deleting mods and the "_" in front of their names.

use super::*;

/// Result of [`mod_delete`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ModDeleteReport {
    /// `EditorFiles` `_MOD].xml` wrappers deleted (sorted).
    pub deleted_editor_files: Vec<PathBuf>,
    /// BuildMenu mod folder removed by `$FROMANNO = 1`.
    pub anno_mod_folder: Option<PathBuf>,
    /// True when the caller must refresh build menus (`UPDATEBUILDMENUS` /
    /// `UPDATEMENUPREVIEW` are GUI-side).
    pub build_menu_changed: bool,
}

fn collect_guid_mod_wrappers(
    dir: &Path,
    prefix_lower: &str,
    out: &mut Vec<PathBuf>,
) -> Result<(), ModManagerError> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) if is_not_found(&error) => return Ok(()),
        Err(error) => return Err(io_error(dir, error)),
    };
    let mut entries: Vec<_> = entries.filter_map(Result::ok).collect();
    entries.sort_by_cached_key(|entry| {
        modtool_core::files::windows_order_key(&entry.file_name().to_string_lossy())
    });
    for entry in entries {
        let path = entry.path();
        let Ok(metadata) = fs::symlink_metadata(&path) else {
            continue;
        };
        if is_link_or_reparse(&metadata) {
            // Never follow links out of EditorFiles.
            continue;
        }
        if metadata.is_dir() {
            collect_guid_mod_wrappers(&path, prefix_lower, out)?;
            continue;
        }
        if !metadata.is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
        if name.starts_with(prefix_lower) && name.contains("_mod].xml") {
            out.push(path);
        }
    }
    Ok(())
}

/// `MODDELETE($DEL_GUID, $FROMANNO = 0)` (44687–44723).
///
/// 1. Recursively searches `editor_files_dir` for `<GUID> *` files whose name
///    contains `_MOD].xml` (case-insensitive, like the Windows wildcard and
///    `StringInStr`) and deletes them. Original `<GUID> [Name].xml` wrappers
///    and other GUIDs are untouched.
/// 2. With `from_anno` and an Anno `mods` directory, scans its immediate
///    folders: when `modtool.tag` line 2 contains `BuildMenu` and the first
///    `//Asset/Values/Standard/GUID` of `assets.xml` equals `del_guid`, that
///    mod folder is removed (`DirRemove(..., 1)`) and scanning stops.
///
/// `del_guid` must be a positive decimal number (no wildcard
/// injection), symlinks/reparse points are never followed, and only
/// `EditorFiles` children are deleted.
pub fn mod_delete(
    editor_files_dir: &Path,
    anno_mods_dir: Option<&Path>,
    del_guid: &str,
    from_anno: bool,
) -> Result<ModDeleteReport, ModManagerError> {
    let guid = validate_guid(del_guid)?;
    let mut report = ModDeleteReport::default();
    let prefix_lower = format!("{guid} ").to_ascii_lowercase();
    let mut files = Vec::new();
    collect_guid_mod_wrappers(editor_files_dir, &prefix_lower, &mut files)?;
    for file in files {
        match fs::remove_file(&file) {
            Ok(()) => report.deleted_editor_files.push(file),
            Err(error) if is_not_found(&error) => {}
            Err(error) => return Err(io_error(&file, error)),
        }
    }

    if from_anno && let Some(mods_dir) = anno_mods_dir {
        for name in list_child_dirs(mods_dir) {
            let folder = mods_dir.join(&name);
            let Some(tag) = read_mod_tag(&folder) else {
                continue;
            };
            if !contains_ci(&tag.content_type, "BuildMenu") {
                continue;
            }
            let assets = assets_xml_in(&folder);
            let Ok(Some(doc)) = read_xml_document(&assets) else {
                continue;
            };
            let Some(asset_guid) = first_asset_guid(&doc) else {
                continue;
            };
            if guids_equal(&asset_guid, guid) {
                remove_dir_all_safe(&folder)?;
                report.anno_mod_folder = Some(folder);
                report.build_menu_changed = true;
                break;
            }
        }
    }
    Ok(report)
}

/// One folder rename planned/applied by `UNDERSCOREMODS`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModRename {
    /// Existing folder name.
    pub from: String,
    /// Target folder name.
    pub to: String,
}

/// Result of [`underscore_mods_dir`] / [`underscore_mods`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UnderscoreReport {
    /// Renames applied (or planned when `dry_run`).
    pub renamed: Vec<ModRename>,
    /// Folders whose computed target equals their current name.
    pub unchanged: Vec<String>,
    /// Folders that kept their name: the new one exists or the folder is in use.
    pub conflicts: Vec<ModRename>,
    /// Renames skipped because the target name failed validation.
    pub rejected: Vec<ModRename>,
    /// Folders starting with `.` (skipped like the original).
    pub hidden: Vec<String>,
    /// Folders without `modtool.tag` (skipped by the original).
    pub without_tag: Vec<String>,
    /// True when no file-system changes were made.
    pub dry_run: bool,
}

impl UnderscoreReport {
    fn merge(&mut self, other: UnderscoreReport) {
        self.renamed.extend(other.renamed);
        self.unchanged.extend(other.unchanged);
        self.conflicts.extend(other.conflicts);
        self.rejected.extend(other.rejected);
        self.hidden.extend(other.hidden);
        self.without_tag.extend(other.without_tag);
    }
}

/// Compute the target folder name of `_UNDERSCOREMODS` for a folder that has
/// a `modtool.tag` (48009–48060).
///
/// * Mode 1 (`modtool_first`): package mods (line 2 contains `MOD package`)
///   get `__` / `-__`; other tagged mods get `_` / `-_`; `Sessions` and
///   `ModTool Logo` mods are left unchanged. Leading `_` (after an optional
///   `-`) is stripped before adding the prefix.
/// * Mode 0: leading `_` (after optional `-`) is stripped; no prefix is
///   added.
///
/// Tag tests use `StringInStr` semantics (case-insensitive substring).
pub fn underscore_rename_target(folder_name: &str, tag: &ModTag, modtool_first: bool) -> String {
    let line = tag.content_type.as_str();
    if modtool_first {
        if contains_ci(line, "MOD package") {
            if let Some(rest) = folder_name.strip_prefix('-') {
                format!("-__{}", strip_leading(rest, '_'))
            } else {
                format!("__{}", strip_leading(folder_name, '_'))
            }
        } else if !contains_ci(line, "Sessions") && !contains_ci(line, "ModTool Logo") {
            if let Some(rest) = folder_name.strip_prefix('-') {
                format!("-_{}", strip_leading(rest, '_'))
            } else {
                format!("_{}", strip_leading(folder_name, '_'))
            }
        } else {
            folder_name.to_owned()
        }
    } else if let Some(rest) = folder_name.strip_prefix('-') {
        format!("-{}", strip_leading(rest, '_'))
    } else {
        strip_leading(folder_name, '_').to_owned()
    }
}

pub(super) fn remove_dir_all_safe(dir: &Path) -> Result<bool, ModManagerError> {
    let metadata = match fs::symlink_metadata(dir) {
        Ok(metadata) => metadata,
        Err(error) if is_not_found(&error) => return Ok(false),
        Err(error) => return Err(io_error(dir, error)),
    };
    if is_link_or_reparse(&metadata) {
        return Err(ModManagerError::Symlink(dir.to_path_buf()));
    }
    if !metadata.is_dir() {
        return Err(ModManagerError::NotADirectory(dir.to_path_buf()));
    }
    fs::remove_dir_all(dir).map_err(|error| io_error(dir, error))?;
    Ok(true)
}

/// `_UNDERSCOREMODS($SFOLDER, $MODE = 1)` (48003–48064) for one root folder.
///
/// Folders starting with `.` are skipped; folders without `modtool.tag` are
/// skipped; the target from [`underscore_rename_target`] is applied with
/// `DirMove`. Existing targets are reported as conflicts and left alone.
/// With `dry_run` nothing is renamed but the plan is returned.
pub fn underscore_mods_dir(
    dir: &Path,
    modtool_first: bool,
    dry_run: bool,
) -> Result<UnderscoreReport, ModManagerError> {
    let mut report = UnderscoreReport {
        dry_run,
        ..UnderscoreReport::default()
    };
    for name in list_child_dirs(dir) {
        if name.starts_with('.') {
            report.hidden.push(name);
            continue;
        }
        let folder = dir.join(&name);
        let Some(tag) = read_mod_tag(&folder) else {
            report.without_tag.push(name);
            continue;
        };
        let target = underscore_rename_target(&name, &tag, modtool_first);
        if target == name {
            report.unchanged.push(name);
            continue;
        }
        if validate_mod_folder_name(&target).is_err() {
            report.rejected.push(ModRename {
                from: name,
                to: target,
            });
            continue;
        }
        let destination = dir.join(&target);
        let blocked =
            destination.exists() || (!dry_run && fs::rename(&folder, &destination).is_err());
        let rename = ModRename {
            from: name,
            to: target,
        };
        if blocked {
            report.conflicts.push(rename);
        } else {
            report.renamed.push(rename);
        }
    }
    Ok(report)
}

/// `UNDERSCOREMODS($MODE = 1)` (47997–48002): runs
/// [`underscore_mods_dir`] on `<anno_path>/mods` and `new_mods_dir`.
pub fn underscore_mods(
    anno_path: &Path,
    new_mods_dir: &Path,
    modtool_first: bool,
    dry_run: bool,
) -> Result<UnderscoreReport, ModManagerError> {
    let mut report = underscore_mods_dir(&anno_path.join("mods"), modtool_first, dry_run)?;
    report.merge(underscore_mods_dir(new_mods_dir, modtool_first, dry_run)?);
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mod_delete_lists_wrappers_in_windows_order() {
        let temp = tempfile::tempdir().unwrap();
        let editor_files = temp.path().join("EditorFiles");
        fs::create_dir_all(&editor_files).unwrap();
        let names = ["-m", "1", "a", "B1", "b10", "b9", "k", "_u"]
            .map(|name| format!("1 [{name} _MOD].xml"));
        for name in &names {
            fs::write(editor_files.join(name), "<ModOps/>").unwrap();
        }
        let report = mod_delete(&editor_files, None, "1", false).unwrap();
        let deleted: Vec<String> = report
            .deleted_editor_files
            .iter()
            .map(|path| path.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(deleted, names);
    }
}
