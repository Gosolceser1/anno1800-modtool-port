//! Back to the settings of the game.

use super::*;
use crate::object_files::newest;

/// Result of a restore operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RestoreOutcome {
    /// Files/directories written or removed.
    pub files: Vec<PathBuf>,
    /// Human-readable summary (English, for logs).
    pub note: String,
}

impl DocklandsController {
    /// `RESTORETRADERS(-1)` (69889): copy the selected source
    /// (`TradeContractFeature` or `TradeContractFeatureBonus`) over the
    /// workspace file and copy the optional `config`/`modgraphics` source
    /// folders when present.
    pub fn restore_traders(&mut self) -> Result<RestoreOutcome, DocklandsError> {
        let source = source_file_path(&self.config);
        if !source.is_file() {
            return Err(DocklandsError::MissingFile(source));
        }
        fs::create_dir_all(&self.config.workspace_dir)
            .map_err(|error| io_error(&self.config.workspace_dir, error))?;
        let destination = self.config.trade_contract_path();
        fs::copy(&source, &destination).map_err(|error| io_error(&source, error))?;
        let mut files = vec![destination];
        for subdirectory in ["config", "modgraphics"] {
            let from = self.config.source_dir.join(subdirectory);
            if from.is_dir() {
                let to = self.config.workspace_dir.join(subdirectory);
                copy_tree(&from, &to, &|_| false)?;
                files.push(to);
            }
        }
        Ok(RestoreOutcome {
            files,
            note: format!("restored traders from {}", source.display()),
        })
    }

    /// `RESTORETRIGGERS(-1)` (69897): replace every workspace
    /// `*ImportTrader*.xml` with the source folder's definitions and refresh
    /// the trigger list.
    pub fn restore_triggers(&mut self) -> Result<RestoreOutcome, DocklandsError> {
        let source = self.config.source_dir.clone();
        if !source.is_dir() {
            return Err(DocklandsError::MissingFile(source));
        }
        fs::create_dir_all(&self.config.workspace_dir)
            .map_err(|error| io_error(&self.config.workspace_dir, error))?;
        let mut removed = 0usize;
        for (name, path) in list_files(&self.config.workspace_dir)? {
            if is_trigger_xml_name(&name) {
                fs::remove_file(&path).map_err(|error| io_error(&path, error))?;
                removed += 1;
            }
        }
        let mut files = Vec::new();
        for (name, path) in list_files(&source)? {
            if !is_trigger_xml_name(&name) {
                continue;
            }
            let destination = self.config.workspace_dir.join(&name);
            fs::copy(&path, &destination).map_err(|error| io_error(&path, error))?;
            files.push(destination);
        }
        self.update_trigger_list()?;
        Ok(RestoreOutcome {
            files,
            note: format!(
                "removed {removed} workspace trigger file(s); restored definitions from {}",
                source.display()
            ),
        })
    }

    /// `RESTORETRIGGERS($NUM)` with a selected row:
    /// restore one trigger definition from the source folder by exact GUID.
    ///
    /// The legacy function used the GUI list selection and `FILEFULLNAME` with
    /// a raw `$ID`; here the GUID is explicit and must match a source
    /// `<GUID> [ImportTrader_...].xml`.
    pub fn restore_trigger(&mut self, guid: Guid) -> Result<RestoreOutcome, DocklandsError> {
        let source = self.config.source_dir.clone();
        let mut matches: Vec<(String, PathBuf)> = list_files(&source)?
            .into_iter()
            .filter(|(name, _)| {
                is_trigger_xml_name(name)
                    && parse_trigger_filename(name).is_some_and(|(file_guid, _)| file_guid == guid)
            })
            .collect();
        let (name, path) = match matches.len() {
            0 => {
                return Err(DocklandsError::TriggerNotFound {
                    guid: guid.to_string(),
                });
            }
            1 => matches.remove(0),
            _ => {
                return Err(DocklandsError::DuplicateTrigger {
                    guid: guid.to_string(),
                    files: matches.into_iter().map(|(name, _)| name).collect(),
                });
            }
        };
        fs::create_dir_all(&self.config.workspace_dir)
            .map_err(|error| io_error(&self.config.workspace_dir, error))?;
        let destination = self.config.workspace_dir.join(&name);
        fs::copy(&path, &destination).map_err(|error| io_error(&path, error))?;
        self.update_trigger_list()?;
        Ok(RestoreOutcome {
            files: vec![destination],
            note: format!("restored trigger {guid} from {}", path.display()),
        })
    }

    /// `RESTOREDOCKLANDS` (69915): reset the Docklands workspace
    /// (`601470`, `DocklandsTrigger.xml`, `data`) from the source folder and
    /// reset the dock trigger state to
    /// [`default_docklands_trigger_state`].
    pub fn restore_docklands(&mut self) -> Result<RestoreOutcome, DocklandsError> {
        let source_dir = self.config.source_dir.clone();
        let main_source = source_dir.join(DOCKLAND_MAIN_FILE);
        let trigger_source = source_dir.join(DOCKLANDS_TRIGGER_FILE);
        if !main_source.is_file() {
            return Err(DocklandsError::MissingFile(main_source));
        }
        if !trigger_source.is_file() {
            return Err(DocklandsError::MissingFile(trigger_source));
        }
        fs::create_dir_all(&self.config.workspace_dir)
            .map_err(|error| io_error(&self.config.workspace_dir, error))?;
        let main_destination = self.config.dockland_main_path();
        let id = DOCKLAND_MAIN_GUID.to_string();
        let main_source = newest(&self.config.editor_files_dir, &id, &main_source);
        fs::copy(&main_source, &main_destination).map_err(|error| io_error(&main_source, error))?;
        let trigger_destination = self.config.docklands_trigger_path();
        fs::copy(&trigger_source, &trigger_destination)
            .map_err(|error| io_error(&trigger_source, error))?;
        let mut files = vec![main_destination, trigger_destination];
        let data_source = source_dir.join("data");
        if data_source.is_dir() {
            let data_destination = self.config.workspace_dir.join("data");
            copy_tree(&data_source, &data_destination, &|_| false)?;
            files.push(data_destination);
        }
        self.state.trigger_state = default_docklands_trigger_state();
        Ok(RestoreOutcome {
            files,
            note: "restored 601470, DocklandsTrigger.xml, data and the default dock trigger state"
                .to_owned(),
        })
    }

    /// `$BTTRADERRESTORE`: `RESTORETRADERS(-1)` +
    /// `RESTOREDOCKLANDS` + `UPDATEDOCKLANDS` (trigger definitions are not
    /// touched, matching the original button).
    pub fn restore_all_settings(&mut self) -> Result<RestoreOutcome, DocklandsError> {
        let traders = self.restore_traders()?;
        let docklands = self.restore_docklands()?;
        let refresh = self.refresh()?;
        let mut files = traders.files;
        files.extend(docklands.files);
        Ok(RestoreOutcome {
            files,
            note: format!(
                "{}; {}; refreshed {} trader(s) and {} trigger(s)",
                traders.note, docklands.note, refresh.trader_count, refresh.trigger_count
            ),
        })
    }

    /// `$CBBONUSMODS`: switch the trader source between the
    /// normal and bonus `TradeContractFeature` files.
    ///
    /// The source file is copied over the workspace file immediately (as the
    /// original did) and the state is refreshed, so unsaved trader edits are
    /// discarded; a GUI should confirm this when edits exist.
    pub fn set_bonus_mode(&mut self, enabled: bool) -> Result<RestoreOutcome, DocklandsError> {
        self.config.bonus_mod_docklands = enabled;
        let source = source_file_path(&self.config);
        if !source.is_file() {
            return Err(DocklandsError::MissingFile(source));
        }
        fs::create_dir_all(&self.config.workspace_dir)
            .map_err(|error| io_error(&self.config.workspace_dir, error))?;
        let destination = self.config.trade_contract_path();
        fs::copy(&source, &destination).map_err(|error| io_error(&source, error))?;
        self.refresh()?;
        Ok(RestoreOutcome {
            files: vec![destination],
            note: format!(
                "bonus traders {}; copied from {}",
                if enabled { "enabled" } else { "disabled" },
                source.display()
            ),
        })
    }
}
