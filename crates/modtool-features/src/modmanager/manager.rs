//! The actions of the MOD manager window.

use super::*;

/// Paths and switches behind the mod-manager data backend.
///
/// `$APPRES = <app>/res`, `$GGTARGET = <app>/new_mods`,
/// `$GGPACKAGES = <app>/new_mods_packages`,
/// `$APPRES & "BonusMods" = <app>/res/BonusMods`, Anno `mods` =
/// `<anno>/mods` and `$G_MODTOOL_FIRST`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModManager {
    /// `@ScriptDir`: ModTool root.
    pub app_dir: PathBuf,
    /// `$GGANNOPATH`: game install root (its `mods` subfolder is managed).
    pub anno_dir: PathBuf,
    /// `$GGTARGET`: ModTool `new_mods` folder.
    pub new_mods_dir: PathBuf,
    /// `$GGPACKAGES`: ModTool package folder.
    pub packages_dir: PathBuf,
    /// `$APPRES & "BonusMods"`: bundled bonus mods.
    pub bonus_mods_dir: PathBuf,
    /// `$G_MODTOOL_FIRST` (`SORTER()` = `"_"` when true).
    pub modtool_first: bool,
}

impl ModManager {
    /// Manager rooted at ModTool `app_dir` and game `anno_dir`, with the
    /// INILOAD defaults (`new_mods`, `new_mods_packages`, `res/BonusMods`,
    /// `modtool_first = true`).
    pub fn new(app_dir: impl Into<PathBuf>, anno_dir: impl Into<PathBuf>) -> Self {
        let app_dir = app_dir.into();
        Self {
            new_mods_dir: app_dir.join("new_mods"),
            packages_dir: app_dir.join("new_mods_packages"),
            bonus_mods_dir: app_dir.join("res").join("BonusMods"),
            app_dir,
            anno_dir: anno_dir.into(),
            modtool_first: true,
        }
    }

    /// Set `$G_MODTOOL_FIRST`.
    pub fn with_modtool_first(mut self, modtool_first: bool) -> Self {
        self.modtool_first = modtool_first;
        self
    }

    /// Override `$GGTARGET`.
    pub fn with_new_mods_dir(mut self, dir: impl Into<PathBuf>) -> Self {
        self.new_mods_dir = dir.into();
        self
    }

    /// `SORTER()` for this manager.
    pub fn sorter(&self) -> &'static str {
        sorter(self.modtool_first)
    }

    /// `<anno>/mods`.
    pub fn mods_dir(&self) -> PathBuf {
        self.anno_dir.join("mods")
    }

    /// `<app>/EditorFiles`.
    pub fn editor_files_dir(&self) -> PathBuf {
        self.app_dir.join("EditorFiles")
    }

    /// `<app>/modgraphics`.
    pub fn modgraphics_dir(&self) -> PathBuf {
        self.app_dir.join("modgraphics")
    }

    /// `<app>/res`.
    pub fn res_dir(&self) -> PathBuf {
        self.app_dir.join("res")
    }

    /// `<app>/Temp`.
    pub fn temp_dir(&self) -> PathBuf {
        self.app_dir.join("Temp")
    }

    /// Load `res/unsupported.guid` for this installation.
    pub fn compatibility(&self) -> Result<CompatibilityList, ModManagerError> {
        CompatibilityList::load(&self.res_dir().join("unsupported.guid"))
    }

    /// [`get_mod_type`] with this manager's `SORTER()`.
    pub fn get_mod_type(
        &self,
        base_dir: &Path,
        mod_name: &str,
    ) -> Result<ModTypeInfo, ModManagerError> {
        get_mod_type(base_dir, mod_name, self.modtool_first)
    }

    /// [`refresh_modman_lists`] for this manager's Anno folder.
    pub fn lists(&self, mode: u8, source_root: Option<&Path>) -> ModManagerLists {
        refresh_modman_lists(&self.anno_dir, source_root, mode, self.modtool_first)
    }

    /// [`PickupLayout`] for this manager.
    pub fn pickup_layout(&self) -> PickupLayout {
        PickupLayout {
            app_dir: self.app_dir.clone(),
            new_mods_dir: self.new_mods_dir.clone(),
            modtool_first: self.modtool_first,
        }
    }

    /// [`pickup_mods`] using this manager's layout.
    pub fn pickup_mods(
        &self,
        texts: &GameTextDictionary,
        mod_name: &str,
    ) -> Result<PickupReport, ModManagerError> {
        pickup_mods(&self.pickup_layout(), texts, mod_name)
    }

    /// Read `<base_dir>/<folder_name>/modtool.desc` like the mod-manager
    /// description editor (64641–64652): each line followed by CRLF, `None`
    /// when the file is missing. `base_dir` is the source root (`$ROOT`) or
    /// `<anno>/mods`.
    pub fn read_description(
        &self,
        base_dir: &Path,
        folder_name: &str,
    ) -> Result<Option<String>, ModManagerError> {
        validate_mod_folder_name(folder_name)?;
        let folder = base_dir.join(folder_name);
        let Some(path) = find_child_ci(&folder, MODTOOL_DESC_FILE).filter(|path| path.is_file())
        else {
            return Ok(None);
        };
        let bytes = fs::read(&path).map_err(|error| io_error(&path, error))?;
        let text = String::from_utf8_lossy(&bytes);
        let mut output = String::new();
        for line in text.trim_start_matches('\u{feff}').lines() {
            output.push_str(line);
            output.push_str("\r\n");
        }
        Ok(Some(output))
    }

    /// Save the description edit (`BTSAVEDESCSOURCE`/`PASSIVE`/`ACTIVE`,
    /// 64661–64687) into `<base_dir>/<folder_name>/modtool.desc`.
    pub fn save_description(
        &self,
        base_dir: &Path,
        folder_name: &str,
        text: &str,
    ) -> Result<PathBuf, ModManagerError> {
        validate_mod_folder_name(folder_name)?;
        let folder = base_dir.join(folder_name);
        let metadata = fs::symlink_metadata(&folder).map_err(|error| {
            if is_not_found(&error) {
                ModManagerError::ModNotFound(folder.clone())
            } else {
                io_error(&folder, error)
            }
        })?;
        if is_link_or_reparse(&metadata) {
            return Err(ModManagerError::Symlink(folder));
        }
        if !metadata.is_dir() {
            return Err(ModManagerError::NotADirectory(folder));
        }
        let path = folder.join(MODTOOL_DESC_FILE);
        write_atomic(&path, text.as_bytes())?;
        Ok(path)
    }

    /// [`mod_delete`] with this manager's `EditorFiles` and Anno `mods`.
    pub fn delete_guid(
        &self,
        del_guid: &str,
        from_anno: bool,
    ) -> Result<ModDeleteReport, ModManagerError> {
        mod_delete(
            &self.editor_files_dir(),
            Some(&self.mods_dir()),
            del_guid,
            from_anno,
        )
    }

    /// Folder name for the mod `source` in the game's `mods` (64790–64800):
    /// ModTool's mods get `_` and packages `__` when they are loaded first,
    /// inactive ones start with `-`.
    pub fn target_name(&self, source: &Path, active: bool) -> String {
        let folder = source.file_name().unwrap_or_default().to_string_lossy();
        let prefix = match (
            self.modtool_first,
            mod_read_tag(source).eq_ignore_ascii_case("MOD package"),
        ) {
            (false, _) => "",
            (true, false) => "_",
            (true, true) => "__",
        };
        format!(
            "{}{prefix}{}",
            if active { "" } else { "-" },
            strip_leading(&folder, '_')
        )
    }

    /// `BTACTIVATEMOD` (64849–64862) / `BTDEACTIVATEMOD` (64863–64876):
    /// toggle a mod folder between active (`name`) and passive (`-name`).
    ///
    /// Activation requires a `-name` source and moves it to `<anno>/mods/name`;
    /// deactivation moves `<anno>/mods/name` to `<anno>/mods/-name`. An
    /// existing destination is an error unless `overwrite` is true, in which
    /// case the existing folder is removed first (the original
    /// `DirRemove(dest, 1)` + `DirMove(..., 1)` behaviour, now explicit).
    pub fn set_mod_active(
        &self,
        folder_name: &str,
        active: bool,
        overwrite: bool,
    ) -> Result<ModMoveOutcome, ModManagerError> {
        validate_mod_folder_name(folder_name)?;
        let mods_dir = self.mods_dir();
        let source = mods_dir.join(folder_name);
        let metadata = fs::symlink_metadata(&source).map_err(|error| {
            if is_not_found(&error) {
                ModManagerError::ModNotFound(source.clone())
            } else {
                io_error(&source, error)
            }
        })?;
        if is_link_or_reparse(&metadata) {
            return Err(ModManagerError::Symlink(source));
        }
        if !metadata.is_dir() {
            return Err(ModManagerError::NotADirectory(source));
        }
        let target_name = if active {
            let Some(rest) = folder_name.strip_prefix('-') else {
                return Err(ModManagerError::NotPassive(folder_name.to_owned()));
            };
            if rest.is_empty() {
                return Err(ModManagerError::InvalidFolderName(folder_name.to_owned()));
            }
            rest.to_owned()
        } else {
            if folder_name.starts_with('-') {
                return Err(ModManagerError::AlreadyPassive(folder_name.to_owned()));
            }
            format!("-{folder_name}")
        };
        validate_mod_folder_name(&target_name)?;
        let destination = mods_dir.join(&target_name);
        let mut replaced_existing = false;
        if destination.exists() {
            if !overwrite {
                return Err(ModManagerError::DestinationExists(target_name));
            }
            remove_dir_all_safe(&destination)?;
            replaced_existing = true;
        }
        fs::rename(&source, &destination).map_err(|error| io_error(&source, error))?;
        Ok(ModMoveOutcome {
            from: source,
            to: destination,
            replaced_existing,
        })
    }

    /// `BTRENAMEMOD` / `PASSIVE` / `ACTIVE` (64690–64721): rename a mod
    /// folder inside `base_dir` (`$ROOT` or `<anno>/mods`).
    ///
    /// Both names are validated; the destination must not already exist
    /// (`DirMove` without overwrite fails in the original). The GUI builds
    /// the passive name by prefixing `-` (64712); pass the exact names here.
    pub fn rename_mod(
        &self,
        base_dir: &Path,
        old_name: &str,
        new_name: &str,
    ) -> Result<ModMoveOutcome, ModManagerError> {
        validate_mod_folder_name(old_name)?;
        validate_mod_folder_name(new_name)?;
        let source = base_dir.join(old_name);
        let metadata = fs::symlink_metadata(&source).map_err(|error| {
            if is_not_found(&error) {
                ModManagerError::ModNotFound(source.clone())
            } else {
                io_error(&source, error)
            }
        })?;
        if is_link_or_reparse(&metadata) {
            return Err(ModManagerError::Symlink(source));
        }
        if !metadata.is_dir() {
            return Err(ModManagerError::NotADirectory(source));
        }
        let destination = base_dir.join(new_name);
        if destination.exists() && old_name.to_lowercase() != new_name.to_lowercase() {
            return Err(ModManagerError::DestinationExists(new_name.to_owned()));
        }
        fs::rename(&source, &destination).map_err(|error| io_error(&source, error))?;
        Ok(ModMoveOutcome {
            from: source,
            to: destination,
            replaced_existing: false,
        })
    }

    /// `BTDELETEMOD` / `BTDELETEPASSIVE` / `BTDELETEACTIVE` folder removal
    /// (64745–64758): recursively delete `<base_dir>/<folder_name>`.
    ///
    /// The original called `DirRemove($PATH, 1)` without validation; the port
    /// requires a single safe folder name and refuses symlinks/reparse
    /// points. Use [`ModManager::delete_guid`] first for `MODDELETE` side
    /// effects.
    pub fn delete_mod_folder(
        &self,
        base_dir: &Path,
        folder_name: &str,
    ) -> Result<PathBuf, ModManagerError> {
        validate_mod_folder_name(folder_name)?;
        let path = base_dir.join(folder_name);
        let metadata = fs::symlink_metadata(&path).map_err(|error| {
            if is_not_found(&error) {
                ModManagerError::ModNotFound(path.clone())
            } else {
                io_error(&path, error)
            }
        })?;
        if is_link_or_reparse(&metadata) {
            return Err(ModManagerError::Symlink(path));
        }
        if !metadata.is_dir() {
            return Err(ModManagerError::NotADirectory(path));
        }
        fs::remove_dir_all(&path).map_err(|error| io_error(&path, error))?;
        Ok(path)
    }

    /// `M_DEFDELETELOADCACHE` (64658–64660): remove `<anno>/mods/.cache`
    /// recursively. Returns `true` when something was removed.
    pub fn clear_loader_cache(&self) -> Result<bool, ModManagerError> {
        let path = self.mods_dir().join(".cache");
        let metadata = match fs::symlink_metadata(&path) {
            Ok(metadata) => metadata,
            Err(error) if is_not_found(&error) => return Ok(false),
            Err(error) => return Err(io_error(&path, error)),
        };
        if is_link_or_reparse(&metadata) {
            return Err(ModManagerError::Symlink(path));
        }
        if metadata.is_dir() {
            fs::remove_dir_all(&path).map_err(|error| io_error(&path, error))?;
        } else {
            fs::remove_file(&path).map_err(|error| io_error(&path, error))?;
        }
        Ok(true)
    }

    /// [`underscore_mods`] for this manager's Anno `mods` and `new_mods`.
    pub fn underscore(&self, dry_run: bool) -> Result<UnderscoreReport, ModManagerError> {
        underscore_mods(
            &self.anno_dir,
            &self.new_mods_dir,
            self.modtool_first,
            dry_run,
        )
    }
}
