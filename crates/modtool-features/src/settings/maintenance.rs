//! The buttons of the About window that work on files.
//!
//! # Mistakes of the original that are corrected
//!
//! * **`UNDERSCOREMODS` orchestration** (47997–48002): previously only the
//!   toggle flag was ported. [`execute_underscore_mods`] now runs the
//!   mod-manager backend over `<game>\mods` and `<app>\new_mods` (the two
//!   roots the source scans) and returns the full [`UnderscoreReport`]
//!   (renamed, unchanged, conflicts, rejected, hidden, without tag).
//!   `DirMove` failures that the source silently ignored are reported as
//!   conflicts/rejections/errors, and paths inside the read-only shipped
//!   distribution are refused with [`SettingsError::ShippedTree`].
//! * **`RELEASEUNUSEDGUIDS` orchestration** (47921–47996):
//!   [`execute_release_unused_guids`] builds the "before" registry from
//!   `Temp\guids.cache` plus the legacy reservations and Docklands texts
//!   (`GETUSEDGUIDSFROMCACHE` / `GETUSEDGUIDS`), rescans the three source
//!   sets through `crate::guid::release_unused_guids` and persists the
//!   rebuilt used-GUID list atomically to `<app>\Temp\guids.cache`
//!   immediately (the source only updated the in-memory `$G_USEDGUIDS` and
//!   waited for `CACHEFILES` at exit). The reported count is the number of
//!   GUIDs actually released, not `max(0, $BEFORE - $AFTER)` which could
//!   report 0 while GUIDs were released and new ones discovered in the
//!   same rescan. The function never edits ModOps files or deletes mods:
//!   the AutoIt function has no such side effect.

use super::*;

/// Confirmation for "Clear cache" / "Clear cache + models" (65718, 65725).
pub const ABOUT_EMPTY_CACHE_CONFIRM: &str = "Empty cache, needs restart";
/// Confirmation for "Re-extract data" (65625).
pub const ABOUT_REEXTRACT_CONFIRM: &str = "Are you sure?";

/// Boolean switch shown as a checkbox in the About dialog
/// (`CREATEABOUTGUI` 65525–65540).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AboutToggle {
    /// `$CHANDLEMAINFACTORY` — `auto_isMainFactory`.
    AutoHandleMainFactory,
    /// `$CINSTALLINTRO` — `intro` (new key; toggling also installs/uninstalls
    /// the intro through [`set_intro`]).
    InstallIntro,
    /// `$CMODTOOLFIRST` — `modtool_first` (toggling also calls
    /// `UNDERSCOREMODS`; [`AboutToggle::set`] only persists the flag here,
    /// callers run [`execute_underscore_mods`] for the folder renaming).
    ModToolFirst,
    /// `$CBACKUPMODS` — `backup_mods`.
    BackupMods,
    /// `$CAUTOINSTALL` — `autoinstall`.
    AutoInstall,
    /// `$CMANUALGUID` — `manual_guid`.
    ManualGuid,
    /// `$CAUTOINSTALLMODELS` — `autoinstallmodels`.
    AutoInstallModels,
    /// `$CUSE_F_KEYS` — `use_f_keys`.
    UseFKeys,
}

impl AboutToggle {
    /// Checkboxes in UI order (65525–65540).
    pub const ALL: [AboutToggle; 8] = [
        AboutToggle::AutoHandleMainFactory,
        AboutToggle::InstallIntro,
        AboutToggle::ModToolFirst,
        AboutToggle::BackupMods,
        AboutToggle::AutoInstall,
        AboutToggle::ManualGuid,
        AboutToggle::AutoInstallModels,
        AboutToggle::UseFKeys,
    ];

    /// Checkbox label (`GUI_TRANSLATE(...)` in the original).
    pub const fn label(self) -> &'static str {
        match self {
            AboutToggle::AutoHandleMainFactory => "Auto-handle IsMainFactory",
            AboutToggle::InstallIntro => "Show ModTool intro",
            AboutToggle::ModToolFirst => "Rename mods to load them first",
            AboutToggle::BackupMods => "Backup mods",
            AboutToggle::AutoInstall => "Auto install mods",
            AboutToggle::ManualGuid => "Manual GUIDs",
            AboutToggle::AutoInstallModels => "Auto install models",
            AboutToggle::UseFKeys => "Use F1 - F6 to switch editors",
        }
    }

    /// `AssetEditor.ini` key backing this checkbox.
    pub const fn ini_key(self) -> &'static str {
        match self {
            AboutToggle::AutoHandleMainFactory => "auto_isMainFactory",
            AboutToggle::InstallIntro => "intro",
            AboutToggle::ModToolFirst => "modtool_first",
            AboutToggle::BackupMods => "backup_mods",
            AboutToggle::AutoInstall => "autoinstall",
            AboutToggle::ManualGuid => "manual_guid",
            AboutToggle::AutoInstallModels => "autoinstallmodels",
            AboutToggle::UseFKeys => "use_f_keys",
        }
    }

    /// Current checkbox state (`_ISCHECKED`, 65572–65611).
    pub fn get(self, settings: &Settings) -> bool {
        match self {
            AboutToggle::AutoHandleMainFactory => settings.auto_handle_main_factory,
            AboutToggle::InstallIntro => settings.intro,
            AboutToggle::ModToolFirst => settings.modtool_first,
            AboutToggle::BackupMods => settings.backup_mods,
            AboutToggle::AutoInstall => settings.auto_install,
            AboutToggle::ManualGuid => settings.manual_guid,
            AboutToggle::AutoInstallModels => settings.auto_install_models,
            AboutToggle::UseFKeys => settings.use_f_keys,
        }
    }

    /// Persist a checkbox change. Side effects are separate: use
    /// [`set_intro`] for [`AboutToggle::InstallIntro`] (installs/uninstalls
    /// the mod) and [`execute_underscore_mods`] for
    /// [`AboutToggle::ModToolFirst`].
    pub fn set(self, settings: &mut Settings, checked: bool) {
        match self {
            AboutToggle::AutoHandleMainFactory => settings.auto_handle_main_factory = checked,
            AboutToggle::InstallIntro => settings.intro = checked,
            AboutToggle::ModToolFirst => settings.modtool_first = checked,
            AboutToggle::BackupMods => settings.backup_mods = checked,
            AboutToggle::AutoInstall => settings.auto_install = checked,
            AboutToggle::ManualGuid => settings.manual_guid = checked,
            AboutToggle::AutoInstallModels => settings.auto_install_models = checked,
            AboutToggle::UseFKeys => settings.use_f_keys = checked,
        }
    }
}

/// File-operation actions of the About dialog that are implemented here.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MaintenanceAction {
    /// `$BTPURGECACHE` (65717–65723): delete `Temp\*.cache`, remove and
    /// recreate `Temp`.
    ClearCache,
    /// `$BTPURGECACHE2` (65724–65731): same, then write the `models` flag so
    /// the next start re-imports models (`CreateCache -f`).
    ClearCacheAndModels,
    /// `$BTREEXTRACT` (65624–65642): delete the extracted data folders,
    /// `modgraphics`, `source_xml` and `Temp`, then recreate `Temp`.
    ReextractData,
}

impl MaintenanceAction {
    /// Confirmation prompt the GUI must show before executing.
    pub const fn confirmation(self) -> &'static str {
        match self {
            MaintenanceAction::ClearCache | MaintenanceAction::ClearCacheAndModels => {
                ABOUT_EMPTY_CACHE_CONFIRM
            }
            MaintenanceAction::ReextractData => ABOUT_REEXTRACT_CONFIRM,
        }
    }

    /// Whether the application must restart afterwards (all three do).
    pub const fn needs_restart(self) -> bool {
        true
    }
}

/// Result of [`execute_maintenance`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MaintenanceOutcome {
    /// Operation that ran.
    pub action: MaintenanceAction,
    /// Directories/files that existed and were removed.
    pub removed_paths: Vec<PathBuf>,
    /// `Temp\*.cache` files that existed and were removed.
    pub removed_cache_files: Vec<PathBuf>,
    /// Whether `Temp` was recreated (always true).
    pub temp_recreated: bool,
    /// Whether the `models` flag was written (only for
    /// [`MaintenanceAction::ClearCacheAndModels`]).
    pub models_flag_written: bool,
    /// Whether the caller must restart afterwards (always true).
    pub needs_restart: bool,
}

fn collect_cache_files(temp_dir: &Path) -> Result<Vec<PathBuf>, SettingsError> {
    let entries = match fs::read_dir(temp_dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(source) => return Err(io_error(temp_dir, source)),
    };
    let mut files: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .filter(|entry| entry.path().is_file())
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("cache"))
        })
        .collect();
    files.sort();
    Ok(files)
}

/// Execute one of the About maintenance actions (`CREATEABOUTGUI`
/// 65624–65731). The caller must have obtained the user's confirmation
/// first; see [`MaintenanceAction::confirmation`].
///
/// * [`MaintenanceAction::ClearCache`] deletes `Temp\*.cache`, removes
///   `Temp`, and recreates `Temp`.
/// * [`MaintenanceAction::ClearCacheAndModels`] does the same, then writes
///   `<app>\models` (`models\r\n`; overwritten atomically instead of the
///   original's append).
/// * [`MaintenanceAction::ReextractData`] removes
///   `EditorFiles\{_lEffects,_lResidents,FeatureUnlock,PopulationLevel7,
///   RewardItemPool,RewardPool,_tAll,Trigger}`, `modgraphics`, `source_xml`
///   and `Temp`, then recreates `Temp`. (`source_XML` in the original is the
///   same directory on Windows; the canonical lower-case name is used here.)
///
/// Only the listed paths below the supplied application root are touched.
/// Symlinks/reparse points are removed as links, never traversed.
pub fn execute_maintenance(
    app_dir: &Path,
    action: MaintenanceAction,
) -> Result<MaintenanceOutcome, SettingsError> {
    let paths = AppPaths::new(app_dir);
    let temp = paths.temp_dir();
    let mut removed_cache_files = Vec::new();
    for file in collect_cache_files(&temp)? {
        if remove_tree(&file)? {
            removed_cache_files.push(file);
        }
    }
    let mut removed_paths = Vec::new();
    match action {
        MaintenanceAction::ClearCache | MaintenanceAction::ClearCacheAndModels => {
            if remove_tree(&temp)? {
                removed_paths.push(temp.clone());
            }
        }
        MaintenanceAction::ReextractData => {
            let editor_files = paths.editor_files_dir();
            let targets = [
                editor_files.join("_lEffects"),
                editor_files.join("_lResidents"),
                editor_files.join("FeatureUnlock"),
                editor_files.join("PopulationLevel7"),
                editor_files.join("RewardItemPool"),
                editor_files.join("RewardPool"),
                editor_files.join("_tAll"),
                editor_files.join("Trigger"),
                paths.modgraphics_dir(),
                paths.source_xml_dir(),
                temp.clone(),
            ];
            for target in targets {
                if remove_tree(&target)? {
                    removed_paths.push(target);
                }
            }
        }
    }
    fs::create_dir_all(&temp).map_err(|error| io_error(&temp, error))?;
    let mut models_flag_written = false;
    if action == MaintenanceAction::ClearCacheAndModels {
        atomic_write(&paths.models_flag(), MODELS_FLAG_CONTENT.as_bytes())?;
        models_flag_written = true;
    }
    Ok(MaintenanceOutcome {
        action,
        removed_paths,
        removed_cache_files,
        temp_recreated: true,
        models_flag_written,
        needs_restart: true,
    })
}

/// Suffix of the release message (`"<n>" & GUI_TRANSLATE(" GUIDs released.")`,
/// 47994). The GUI translates this key through its translation table.
pub const GUID_RELEASED_SUFFIX: &str = " GUIDs released.";

fn absolute_path(path: &Path) -> PathBuf {
    std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf())
}

/// Component-wise case-insensitive containment (`path` is `base` or below it).
fn path_within(path: &Path, base: &Path) -> bool {
    let path_abs = absolute_path(path);
    let base_abs = absolute_path(base);
    if let (Ok(path_real), Ok(base_real)) =
        (fs::canonicalize(&path_abs), fs::canonicalize(&base_abs))
        && path_real.starts_with(&base_real)
    {
        return true;
    }
    let components = |value: &Path| -> Vec<String> {
        value
            .components()
            .map(|component| component.as_os_str().to_string_lossy().to_lowercase())
            .collect()
    };
    let path_parts = components(&path_abs);
    let base_parts = components(&base_abs);
    !base_parts.is_empty()
        && path_parts.len() >= base_parts.len()
        && path_parts[..base_parts.len()] == base_parts[..]
}

/// Whether `path` lies inside the read-only shipped `ModTool_5.5/` tree.
///
/// Mirrors `startup::guard_writable_app_dir` and
/// `quicksave::cleanup_refuses_shipped_tree`: a structural ancestor named
/// `ModTool_5.5` that contains `ModTool/res`, or the workspace's own
/// `ModTool_5.5` directory (derived from `CARGO_MANIFEST_DIR`).
pub fn path_in_shipped_distribution(path: &Path) -> bool {
    let absolute = absolute_path(path);
    for ancestor in absolute.ancestors() {
        let named_distribution = ancestor
            .file_name()
            .is_some_and(|name| name.eq_ignore_ascii_case("ModTool_5.5"));
        if named_distribution && ancestor.join("ModTool").join("res").is_dir() {
            return true;
        }
    }
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    if let Some(workspace) = manifest.parent().and_then(Path::parent) {
        let shipped = workspace.join("ModTool_5.5");
        if path_within(&absolute, &shipped) {
            return true;
        }
    }
    false
}

fn refuse_shipped_roots(app_dir: &Path, extra_root: Option<&Path>) -> Result<(), SettingsError> {
    if path_in_shipped_distribution(app_dir) {
        return Err(SettingsError::ShippedTree(app_dir.to_path_buf()));
    }
    if let Some(root) = extra_root
        && path_in_shipped_distribution(root)
    {
        return Err(SettingsError::ShippedTree(root.to_path_buf()));
    }
    Ok(())
}

/// Result of [`execute_underscore_mods`] (`UNDERSCOREMODS`, 47997–48002).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UnderscoreModsOutcome {
    /// Combined rename report for `<game>\mods` (first root) and
    /// `<app>\new_mods` (second root).
    pub report: UnderscoreReport,
    /// `<game>\mods` (first root scanned by `UNDERSCOREMODS`).
    pub game_mods_dir: PathBuf,
    /// `<app>\new_mods` (`$GGTARGET`, second root scanned).
    pub new_mods_dir: PathBuf,
    /// `$G_MODTOOL_FIRST` mode: `true` prefixes `_`/`__` (and `-_`/`-__`
    /// for passive mods), `false` strips the leading `_`.
    pub modtool_first: bool,
}

/// `UNDERSCOREMODS($MODE = 1)` (47997–48002) / `_UNDERSCOREMODS`
/// (48003–48064): rename the mod folders of `<game>\mods` and
/// `<app>\new_mods` so mods sort first (`_`/`__`, `-`-prefixed variants) or
/// back (strip leading `_`).
///
/// Delegates to [`crate::modmanager::underscore_mods`] (which reports
/// hidden folders, folders without `modtool.tag`, conflicts and invalid
/// targets instead of silently failing like `DirMove`). Both `app_dir` and
/// `game_dir` inside the read-only shipped distribution are refused with
/// [`SettingsError::ShippedTree`].
pub fn execute_underscore_mods(
    app_dir: &Path,
    game_dir: &Path,
    modtool_first: bool,
) -> Result<UnderscoreModsOutcome, SettingsError> {
    refuse_shipped_roots(app_dir, Some(game_dir))?;
    let paths = AppPaths::new(app_dir);
    let game_mods_dir = game_dir.join("mods");
    let new_mods_dir = paths.new_mods_dir();
    let report = underscore_mods(game_dir, &new_mods_dir, modtool_first, false)?;
    Ok(UnderscoreModsOutcome {
        report,
        game_mods_dir,
        new_mods_dir,
        modtool_first,
    })
}

/// Result of [`execute_release_unused_guids`] (`RELEASEUNUSEDGUIDS(2)`,
/// 47948–47996).
#[derive(Debug, Clone)]
pub struct ReleaseUnusedGuidsOutcome {
    /// Previously known mod-range GUIDs no longer referenced by any scanned
    /// file. The count is the `<n>` in `"<n> GUIDs released."`.
    pub released: Vec<u32>,
    /// Mod-range GUIDs newly discovered by the rescan.
    pub added: Vec<u32>,
    /// XML files parsed (`EditorFiles\_tAll\*_MOD].xml`, game mods, target
    /// mods).
    pub scanned_files: usize,
    /// Non-fatal diagnostics (unreadable XML, missing directories, ...).
    pub warnings: Vec<String>,
    /// `<app>\Temp\guids.cache` rewritten with the rebuilt used-GUID list.
    pub cache_path: PathBuf,
    /// Number of GUIDs written to `guids.cache`.
    pub cache_entries: usize,
    /// The rebuilt used-GUID registry (legacy reservations and non-mod GUIDs
    /// preserved).
    pub registry: GuidRegistry,
}

impl ReleaseUnusedGuidsOutcome {
    /// Number of GUIDs released (the `<n>` of the notice).
    pub fn released_count(&self) -> usize {
        self.released.len()
    }
}

/// Pick the Docklands texts file whose `//Text/GUID` values are preserved
/// (`$APPTEMP\Docklands\data\config\gui\texts_<lang>.xml`, 57449–57458);
/// falls back to the first `texts_*.xml` present.
fn docklands_release_texts(temp_dir: &Path, game_language: &GameLanguage) -> Option<PathBuf> {
    let dir = temp_dir
        .join("Docklands")
        .join("data")
        .join("config")
        .join("gui");
    let preferred = dir.join(game_language.text_file_name());
    if preferred.is_file() {
        return Some(preferred);
    }
    let entries = fs::read_dir(&dir).ok()?;
    let mut candidates: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.is_file())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| {
                    let lower = name.to_ascii_lowercase();
                    lower.starts_with("texts_") && lower.ends_with(".xml")
                })
        })
        .collect();
    candidates.sort();
    candidates.into_iter().next()
}

/// `RELEASEUNUSEDGUIDS(2)` (47948–47996) + `RELEASEUNUSEDGUIDS_XMLGET`
/// (47921–47947): rescan the mod XML files, rebuild the used-GUID registry
/// and release the GUIDs that are no longer referenced.
///
/// Sources match the original order: (1) `EditorFiles\_tAll\*_MOD].xml`,
/// (2) `<game>\mods\<mod>\data\config\export\main\asset\assets.xml`, and
/// (3) `<app>\new_mods\<mod>\...\assets.xml` (with the `SORTER()` prefix
/// resolved by [`crate::guid::release_unused_guids`]). Each file contributes
/// `//Standard/GUID`, `//Standard/InfoDescription`, `//Skin/SkinName` and
/// `//Skin/SkinDescription` values at or above [`BASE_GUID_LOWEST`]. The
/// scan is read-only; the only write is the rebuilt used-GUID list saved
/// atomically to `<app>\Temp\guids.cache` (the port's equivalent of
/// `CACHEFILES` writing `$G_USEDGUIDS`), because the port has no process
/// global array. There is no ModOps rewrite and no `MODDELETE`: the AutoIt
/// function only updates the used-GUID list.
///
/// Deliberate deviation: the returned count is the number of GUIDs actually
/// released (`report.released.len()`), not the legacy
/// `max(0, $BEFORE - $AFTER)` arithmetic which reported 0 when new GUIDs
/// were discovered in the same rescan as released ones.
pub fn execute_release_unused_guids(
    app_dir: &Path,
    game_dir: &Path,
    modtool_first: bool,
    game_language: &GameLanguage,
) -> Result<ReleaseUnusedGuidsOutcome, SettingsError> {
    refuse_shipped_roots(app_dir, Some(game_dir))?;
    let paths = AppPaths::new(app_dir);
    let temp = paths.temp_dir();
    let cache_path = temp.join(GUID_CACHE_FILE_NAME);
    let docklands_texts = docklands_release_texts(&temp, game_language);
    // `GETUSEDGUIDSFROMCACHE` / `GETUSEDGUIDS`: reservations, Docklands text
    // GUIDs and the cached used list form the "before" registry. The legacy
    // `ADDUSEDGUID` threshold is `$G_BASEGUIDLOWEST` (1400000000).
    let used = load_used_guids(&cache_path, docklands_texts.as_deref(), BASE_GUID_LOWEST);
    let roots = ReleaseRoots {
        modtool_xml_dir: Some(paths.editor_files_all_dir()),
        game_mods_dir: Some(game_dir.join("mods")),
        target_mods_dir: Some(paths.new_mods_dir()),
        target_prefix: Some(sort_prefix(modtool_first).to_owned()),
        docklands_texts,
    };
    let report = release_unused_guids(&used.registry, &roots);
    // Persist the rebuilt list (`$G_USEDGUIDS` holds only values at or above
    // `$G_BASEGUIDLOWEST`; `< base` collision records stay registry-only).
    let mut cache = GuidCache::new();
    for guid in report.registry.guids() {
        if guid.value() >= BASE_GUID_LOWEST {
            cache.insert(guid.value());
        }
    }
    let cache_entries = cache.len();
    cache.save(&cache_path)?;
    Ok(ReleaseUnusedGuidsOutcome {
        released: report.released,
        added: report.added,
        scanned_files: report.scanned_files,
        warnings: report.warnings,
        cache_path,
        cache_entries,
        registry: report.registry,
    })
}
