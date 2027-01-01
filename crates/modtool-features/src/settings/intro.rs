//! The intro film as a mod: INSTALLINTRO and UNINSTALLINTRO.
//!
//! # Mistakes of the original that are corrected
//!
//! * **`G_INTRO` was not persisted** (38487, 65677–65684, no INI key), so
//!   every launch reinstalled the intro. A new `intro` key stores it (also
//!   only when `false`, i.e. non-default), and
//!   [`set_intro`]/[`apply_intro_setting`] keep the flag and the game files
//!   in sync.
//! * **Intro copy/removal** ignored missing source directories and only
//!   checked whether the destination `assets.xml` existed (`INSTALLINTRO`
//!   74484–74489, `UNINSTALLINTRO` 74490–74494),
//!   so a partially copied or stale intro mod was never repaired.
//!   [`install_intro`] validates the source, repairs unless both the mod
//!   assets and `intro_vid.bik` are present, and never follows symlinks.

use super::*;

/// Paths touched by the intro mod helpers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IntroPaths {
    /// Source mod shipped with ModTool: `<app>\res\ModToolLogo`.
    pub source_dir: PathBuf,
    /// Source `assets.xml`.
    pub source_assets: PathBuf,
    /// Source `intro_vid.bik`.
    pub source_video: PathBuf,
    /// Installed mod: `<game>\mods\ModToolLogo`.
    pub installed_dir: PathBuf,
    /// Disabled/temporary mod: `<game>\mods\_ModToolLogo`.
    pub disabled_dir: PathBuf,
    /// Installed `assets.xml`.
    pub installed_assets: PathBuf,
    /// Installed `intro_vid.bik`.
    pub installed_video: PathBuf,
    /// Game intro video target: `<game>\data\ui\video\intro_vid.bik`.
    pub game_video: PathBuf,
}

/// Compute the intro-mod paths from the application and game folders.
pub fn intro_paths(app_dir: &Path, game_dir: &Path) -> IntroPaths {
    let source_dir = AppPaths::new(app_dir).intro_source_dir();
    let mods_dir = game_dir.join("mods");
    let installed_dir = mods_dir.join(INTRO_MOD_NAME);
    let disabled_dir = mods_dir.join(INTRO_DISABLED_MOD_NAME);
    IntroPaths {
        source_assets: source_dir.join(ASSET_XML_RELATIVE_PATH),
        source_video: source_dir.join(INTRO_VIDEO_RELATIVE_PATH),
        installed_assets: installed_dir.join(ASSET_XML_RELATIVE_PATH),
        installed_video: installed_dir.join(INTRO_VIDEO_RELATIVE_PATH),
        game_video: game_dir.join(INTRO_VIDEO_RELATIVE_PATH),
        source_dir,
        installed_dir,
        disabled_dir,
    }
}

/// Direction of an intro operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum IntroAction {
    /// `INSTALLINTRO` (74484–74489).
    Install,
    /// `UNINSTALLINTRO` (74490–74494).
    Uninstall,
}

/// Outcome of [`install_intro`] / [`uninstall_intro`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IntroOutcome {
    /// What was performed.
    pub action: IntroAction,
    /// Installed mod directory (`<game>\mods\ModToolLogo`).
    pub installed_dir: PathBuf,
    /// True when the mod tree was copied on install.
    pub copied: bool,
    /// Paths that existed and were removed.
    pub removed: Vec<PathBuf>,
    /// True when `<game>\data\ui\video\intro_vid.bik` was removed.
    pub video_removed: bool,
}

/// `INSTALLINTRO` (74484–74489): remove `mods\_ModToolLogo` and a copy
/// switched off with "-", and copy `res\ModToolLogo` to
/// `<game>\mods\ModToolLogo` unless the intro is already fully installed.
///
/// Fixes over the original: the source tree is validated (a missing source
/// used to be a silent no-op), and the destination is considered installed
/// only when both `assets.xml` and `intro_vid.bik` exist, so a partial or
/// stale copy is repaired. Existing files are overwritten; unrelated files
/// in the destination are left alone (like `DirCopy(..., 1)`). Symlinks in
/// the source tree, at the destination root, or at an overwritten destination
/// entry are rejected rather than followed.
pub fn install_intro(app_dir: &Path, game_dir: &Path) -> Result<IntroOutcome, SettingsError> {
    let paths = intro_paths(app_dir, game_dir);
    if !paths.source_dir.is_dir() {
        return Err(SettingsError::IntroSourceMissing(paths.source_dir));
    }
    if !paths.source_assets.is_file() {
        return Err(SettingsError::IntroSourceMissing(paths.source_assets));
    }
    if !paths.source_video.is_file() {
        return Err(SettingsError::IntroSourceMissing(paths.source_video));
    }
    if let Ok(existing) = fs::symlink_metadata(&paths.installed_dir)
        && existing.file_type().is_symlink()
    {
        return Err(SettingsError::UnsafeEntry(paths.installed_dir));
    }
    let mut removed = Vec::new();
    let switched_off = switched_off_dir(game_dir);
    for old in [&paths.disabled_dir, &switched_off] {
        if remove_tree(old)? {
            removed.push(old.clone());
        }
    }
    let already_installed = paths.installed_assets.is_file() && paths.installed_video.is_file();
    let copied = if already_installed {
        false
    } else {
        copy_tree(&paths.source_dir, &paths.installed_dir)?;
        true
    };
    spell_types(&paths.installed_assets)?;
    Ok(IntroOutcome {
        action: IntroAction::Install,
        installed_dir: paths.installed_dir,
        copied,
        removed,
        video_removed: false,
    })
}

/// The intro the original ships says `Type="AddNextSibling"`; the one in the game gets the
/// spelling of the loader's documentation, like everything the port writes - also one that an
/// older version installed. Nothing else in the file changes; a file that is no text, or a
/// link, is left alone.
fn spell_types(assets: &Path) -> Result<(), SettingsError> {
    let is_plain_file = fs::symlink_metadata(assets).is_ok_and(|entry| entry.is_file());
    let Some(text) = is_plain_file
        .then(|| fs::read_to_string(assets).ok())
        .flatten()
    else {
        return Ok(());
    };
    match modtool_core::modop_type::with_canonical_types(&text) {
        Some(spelled) => modtool_core::files::atomic_write(assets, spelled.as_bytes())
            .map_err(|error| io_error(assets, error)),
        None => Ok(()),
    }
}

/// `UNINSTALLINTRO` (74490–74494): remove `mods\_ModToolLogo`,
/// `mods\ModToolLogo`, a copy switched off with "-", and
/// `<game>\data\ui\video\intro_vid.bik`.
pub fn uninstall_intro(game_dir: &Path) -> Result<IntroOutcome, SettingsError> {
    let mods_dir = game_dir.join("mods");
    let installed_dir = mods_dir.join(INTRO_MOD_NAME);
    let disabled_dir = mods_dir.join(INTRO_DISABLED_MOD_NAME);
    let game_video = game_dir.join(INTRO_VIDEO_RELATIVE_PATH);
    let mut removed = Vec::new();
    for old in [disabled_dir, switched_off_dir(game_dir)] {
        if remove_tree(&old)? {
            removed.push(old);
        }
    }
    if remove_tree(&installed_dir)? {
        removed.push(installed_dir.clone());
    }
    let video_removed = remove_tree(&game_video)?;
    if video_removed {
        removed.push(game_video);
    }
    Ok(IntroOutcome {
        action: IntroAction::Uninstall,
        installed_dir,
        copied: false,
        removed,
        video_removed,
    })
}

/// About-dialog "Show ModTool intro" checkbox handler (65677–65684): perform
/// the install/uninstall and persist `intro` only when the file operation
/// succeeds.
pub fn set_intro(
    settings: &mut Settings,
    app_dir: &Path,
    game_dir: &Path,
    enabled: bool,
) -> Result<IntroOutcome, SettingsError> {
    let outcome = if enabled {
        install_intro(app_dir, game_dir)?
    } else {
        uninstall_intro(game_dir)?
    };
    settings.intro = enabled;
    Ok(outcome)
}

/// Startup hook (`_STARTUP` 43048–43052): install or uninstall the intro
/// according to the persisted [`Settings::intro`] flag. An intro that the
/// user switched off with the mod loader's "-" is left as it is.
pub fn apply_intro_setting(
    settings: &Settings,
    app_dir: &Path,
    game_dir: &Path,
) -> Result<IntroOutcome, SettingsError> {
    if !settings.intro {
        return uninstall_intro(game_dir);
    }
    if switched_off_dir(game_dir).is_dir() {
        // Switched off by the user with the mod loader's "-": the start makes
        // no second copy beside it. The box in the program brings it back.
        return Ok(IntroOutcome {
            action: IntroAction::Install,
            installed_dir: intro_paths(app_dir, game_dir).installed_dir,
            copied: false,
            removed: Vec::new(),
            video_removed: false,
        });
    }
    install_intro(app_dir, game_dir)
}

/// `<game>\mods\-ModToolLogo`: the intro, switched off the mod loader's way.
fn switched_off_dir(game_dir: &Path) -> PathBuf {
    game_dir.join("mods").join(INTRO_SWITCHED_OFF_MOD_NAME)
}
