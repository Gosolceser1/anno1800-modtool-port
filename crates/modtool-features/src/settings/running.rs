//! Ending and restarting the program, and the mark of a crash.
//!
//! # Mistakes of the original that are corrected
//!
//! * **`EXITAPP`/`RELOADAPP` cache and cleanup**: `EXITAPP` compared a
//!   hard-coded string and `RELOADAPP` skipped `CACHEFILES` entirely and
//!   launched the old `AssetEditor.exe` without waiting (65744–65749).
//!   Both plans now request cache writing when `use_cache` is enabled;
//!   restarting is the caller's job — `app::run` rebuilds the engine
//!   in-process via `AboutOutcome`/`apply_about_outcome` — never a spawn
//!   of the legacy executable.

use super::*;

/// Write `<app>\Temp\app_running` (`_STARTUP` 42987–42989).
pub fn mark_app_running(app_dir: &Path) -> Result<PathBuf, SettingsError> {
    let path = AppPaths::new(app_dir).running_marker();
    atomic_write(&path, APP_RUNNING_CONTENT.as_bytes())?;
    Ok(path)
}

/// Whether the crash marker from a previous run exists (42958).
pub fn app_running_marker_present(app_dir: &Path) -> bool {
    AppPaths::new(app_dir).running_marker().is_file()
}

/// Delete `<app>\Temp\app_running` (61318, 65746); returns whether it existed.
pub fn clear_app_running(app_dir: &Path) -> Result<bool, SettingsError> {
    let path = AppPaths::new(app_dir).running_marker();
    match fs::remove_file(&path) {
        Ok(()) => Ok(true),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(source) => Err(io_error(&path, source)),
    }
}

/// Plan returned by [`prepare_exit`] (`EXITAPP`, 61313–61323).
///
/// After this call the configuration is saved and the crash marker removed.
/// The GUI/cache layers must still: perform the cache write when
/// [`Self::write_caches`] is true (`CACHEFILES`, 61317), hide history,
/// destroy the cursor, close the library handle, stop the watchdog and shut
/// GDI+ down, then exit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExitPlan {
    /// Configuration file written by [`Settings::save`].
    pub settings_path: PathBuf,
    /// Whether `CACHEFILES` should run (`$G_USECACHE = "1"`, 61317).
    pub write_caches: bool,
    /// Whether `Temp\app_running` existed and was removed.
    pub running_marker_removed: bool,
    /// True whenever the caller still has to perform GUI/process cleanup.
    pub gui_cleanup_required: bool,
}

/// `EXITAPP` backend: save the INI, request cache writing when `use_cache` is
/// enabled, and remove the `app_running` marker.
pub fn prepare_exit(settings: &mut Settings, app_dir: &Path) -> Result<ExitPlan, SettingsError> {
    let saved = settings.save(app_dir)?;
    let write_caches = settings.use_cache;
    let running_marker_removed = clear_app_running(app_dir)?;
    Ok(ExitPlan {
        settings_path: saved.path,
        write_caches,
        running_marker_removed,
        gui_cleanup_required: true,
    })
}

/// Plan returned by [`prepare_restart`] (`RELOADAPP`, 65744–65749).
///
/// The original saved the INI, deleted `app_running`, launched the old
/// `AssetEditor.exe` and exited without waiting or writing caches. The port
/// returns the saved path and cache request; the caller performs the restart
/// (`modtool-gui::app::run` consumes the F44 `AboutOutcome` through
/// `settings_ui::take_restart_request` / `apply_about_outcome` and rebuilds
/// the engine in-process) and never launches the legacy executable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RestartPlan {
    /// Configuration file written by [`Settings::save`].
    pub settings_path: PathBuf,
    /// Whether cache files should be written before restarting. The original
    /// skipped this; the fix keeps `use_cache` semantics consistent.
    pub write_caches: bool,
    /// Whether `Temp\app_running` existed and was removed.
    pub running_marker_removed: bool,
}

/// `RELOADAPP` backend: save the INI, request cache writing when enabled and
/// remove the crash marker. The caller performs the restart (in-process
/// rebuild in `modtool-gui::app::run`).
pub fn prepare_restart(
    settings: &mut Settings,
    app_dir: &Path,
) -> Result<RestartPlan, SettingsError> {
    let saved = settings.save(app_dir)?;
    let write_caches = settings.use_cache;
    let running_marker_removed = clear_app_running(app_dir)?;
    Ok(RestartPlan {
        settings_path: saved.path,
        write_caches,
        running_marker_removed,
    })
}
