//! Saving, and giving every file back when nothing is saved.

use super::*;

/// Result of [`WorldMapEditor::close`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CloseReport {
    /// `true` when the edited XML was converted back to `world_map_01.fc`.
    pub saved: bool,
    /// `true` when `.last` backups were restored because changes were
    /// discarded.
    pub restored: bool,
    /// `world_map_01.xml` removed.
    pub xml_removed: bool,
    /// Non-fatal problems (missing backups).
    pub warnings: Vec<String>,
}

impl WorldMapEditor {
    /// Write the edited map to `world_map_01.fc` (`hextofc`).
    pub fn save_fc(&self) -> Result<(), WorldMapError> {
        let xml = fs::read(&self.xml_path).map_err(|source| io_error(&self.xml_path, source))?;
        write_atomic(&self.layout.fc_path(), &xml_to_fc_bytes(&xml)?)?;
        Ok(())
    }

    /// `$BTCLOSE` / `$BTSAVECLOSE` / `$GUI_EVENT_CLOSE` (source 77424–77457):
    /// finish editing the world map.
    ///
    /// * With `save_changes = true` and pending edits, the XML is converted
    ///   back to `world_map_01.fc` (in-process `hextofc`) and saved
    ///   atomically; the working `.xml` is removed.
    /// * With `save_changes = false` and pending edits, the `.fc.last` and
    ///   `assets.xml.last` backups are restored (when they exist), the
    ///   pre-open contents of every `texts_*.xml` are restored, files created
    ///   by the session operations are removed, files deleted by them are
    ///   written back, and the `.xml` is removed.
    /// * With no pending edits the `.xml` is simply removed.
    ///
    /// The asset, texts and session files are written as each operation runs;
    /// the snapshots taken on open/at the first touch are what roll those
    /// writes back when the user discards. This fixes the legacy discard path,
    /// which only restored `.fc`/`assets.xml` and could leave a deleted
    /// session's files missing or a created session's files orphaned. If the
    /// asset did not exist when the editor opened, a newly created asset is
    /// deleted on discard.
    pub fn close(&mut self, save_changes: bool) -> Result<CloseReport, WorldMapError> {
        let mut report = CloseReport::default();
        let xml_path = self.xml_path.clone();
        if self.changed && save_changes {
            self.save_fc()?;
            report.saved = true;
            self.file_backups.clear();
            self.text_backups.clear();
        } else if self.changed && !save_changes {
            let fc_backup = self.layout.fc_backup_path();
            let mut fc_restored = false;
            if fc_backup.is_file() {
                fs::copy(&fc_backup, self.layout.fc_path())
                    .map_err(|source| io_error(&self.layout.fc_path(), source))?;
                report.restored = true;
                fc_restored = true;
            } else {
                report.warnings.push(format!(
                    "backup {} not found; world_map_01.fc left unchanged",
                    fc_backup.display()
                ));
            }
            let asset_backup = self.layout.asset_backup_path();
            if asset_backup.is_file() {
                fs::copy(&asset_backup, self.layout.asset_path())
                    .map_err(|source| io_error(&self.layout.asset_path(), source))?;
                report.restored = true;
            } else if self.asset_existed_at_open {
                report.warnings.push(format!(
                    "backup {} not found; assets.xml left unchanged",
                    asset_backup.display()
                ));
            } else if self.layout.asset_path().exists() {
                fs::remove_file(self.layout.asset_path())
                    .map_err(|source| io_error(&self.layout.asset_path(), source))?;
                // The asset was created during this session; remove the empty
                // export/main/asset directories it introduced as well.
                let asset_path = self.layout.asset_path();
                if let Some(parent) = asset_path.parent() {
                    prune_empty_dirs(parent.to_path_buf(), &self.layout.session_mod_dir());
                }
                report.restored = true;
            }
            // Restore created/overwritten/deleted session files and preview
            // images.
            if !self.file_backups.is_empty() {
                restore_file_backups(&self.file_backups, &self.layout.session_mod_dir())?;
                report.restored = true;
            }
            if !self.text_backups.is_empty() {
                restore_file_backups(&self.text_backups, &self.layout.session_mod_dir())?;
                report.restored = true;
            }
            self.file_backups.clear();
            self.text_backups.clear();
            self.mod_texts = self.mod_texts_at_open.clone();
            self.rebuild_names();
            self.selected_session = None;
            self.selected_connection = None;
            self.route.clear();
            if fc_restored {
                // Rebuild the working XML from the restored .fc so the model
                // reflects the discarded state before the XML is removed.
                let fc_bytes = fs::read(self.layout.fc_path())
                    .map_err(|source| io_error(&self.layout.fc_path(), source))?;
                let xml_bytes = fc_to_xml_bytes(&fc_bytes)?;
                write_atomic(&xml_path, &xml_bytes)?;
            }
            let _ = self.reload_model();
            self.changed = false;
        }
        self.file_backups.clear();
        self.text_backups.clear();
        if xml_path.exists() {
            fs::remove_file(&xml_path).map_err(|source| io_error(&xml_path, source))?;
            report.xml_removed = true;
        }
        self.changed = false;
        Ok(report)
    }
}

pub(super) fn collect_files_under(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_files_under(&path, out);
        } else if path.is_file() {
            out.push(path);
        }
    }
}

fn prune_empty_dirs(mut dir: PathBuf, stop: &Path) {
    while dir != stop && dir.starts_with(stop) {
        if fs::remove_dir(&dir).is_err() {
            break;
        }
        match dir.parent() {
            Some(parent) => dir = parent.to_path_buf(),
            None => break,
        }
    }
}

/// Restore a file-backup map: write back saved bytes, remove files that did
/// not exist before, and prune directories emptied by those removals.
pub(super) fn restore_file_backups(
    backups: &BTreeMap<PathBuf, Option<Vec<u8>>>,
    stop_dir: &Path,
) -> Result<(), WorldMapError> {
    for (path, bytes) in backups {
        match bytes {
            Some(bytes) => write_atomic(path, bytes)?,
            None => {
                if path.exists() {
                    fs::remove_file(path).map_err(|source| io_error(path, source))?;
                }
                if let Some(parent) = path.parent() {
                    prune_empty_dirs(parent.to_path_buf(), stop_dir);
                }
            }
        }
    }
    Ok(())
}
