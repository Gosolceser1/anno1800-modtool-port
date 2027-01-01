//! Settings, first start, help pages, intro, start options and the file work
//! of the About window. The windows are in `modtool-gui`.

use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use modtool_core::asset_xml::{Document, NodeId};
use modtool_mods::guid::GuidRegistry;
use thiserror::Error;

use crate::guid::{
    CACHE_FILE_NAME as GUID_CACHE_FILE_NAME, GuidCache, ReleaseRoots, load_used_guids,
    release_unused_guids,
};
use crate::modmanager::{UnderscoreReport, underscore_mods};
use crate::translation::{
    GameLanguage, Language, html_home_path, resolve_game_language_fallback, sort_prefix,
};

mod first_run;
mod help;
mod ini;
mod intro;
mod maintenance;
mod paths;
mod running;
mod start_options;
mod text;

pub use first_run::*;
pub use help::*;
pub use ini::*;
pub use intro::*;
pub use maintenance::*;
pub use paths::*;
pub use running::*;
pub use start_options::*;
pub use text::*;

/// `$G_VERSION` (38452) in ModTool 5.5.
pub const APP_VERSION: &str = "24.10.2022";

/// `$G_BASEGUIDLOWEST` (38958) and `$G_GUID_MIN` (38600).
pub const BASE_GUID_LOWEST: u32 = 1_400_000_000;
/// `$G_BASEGUIDHIGHEST` (38959) and `$G_GUID_MAX` (38601).
pub const BASE_GUID_HIGHEST: u32 = 2_100_000_000;
/// Lowest GUID accepted by `GETUSERGUID` / `LANGVALID` (38600).
pub const GUID_MIN: u32 = 1_400_000_000;
/// Highest GUID accepted by `GETUSERGUID` / `LANGVALID` (38601).
pub const GUID_MAX: u32 = 2_100_000_000;
/// `$G_BASEGUID` default (38957, INILOAD 55122).
pub const DEFAULT_BASE_GUID: u32 = 1_400_000_000;
/// `$G_MOD_AUTHOR` default (38960).
pub const DEFAULT_USER_NAME: &str = "Pogobuckel";
/// `$GGANNOPATH` fallback (38956, INILOAD 55118).
pub const DEFAULT_GAME_PATH: &str = r"C:\Games\Anno 1800";
/// `$G_EDITOR` default (38872).
pub const DEFAULT_EDITOR: &str = "notepad.exe";
/// `$G_LVFONT` default (38671).
pub const DEFAULT_LIST_FONT: &str = "Bookman Old Style";
/// `$G_LATEST_DATAFILE` default (INILOAD 55124).
pub const DEFAULT_LATEST_DATAFILE: &str = "data22.rda";
/// `$G_XMLLINT` effective default (INILOAD 55133; legacy read/write only).
pub const DEFAULT_XMLLINT_OPTIONS: &str = "--format --encode ISO-8859-1";
/// `$G_LF_PRODUCT` effective default (`_STARTUP` 43027).
pub const DEFAULT_LAST_PRODUCT: &str = "1010192";
/// `$G_LF_FARM` effective default (`_STARTUP` 43028).
pub const DEFAULT_LAST_FARM: &str = "1010330";
/// `$G_LF_FACTORY` effective default (`_STARTUP` 43029).
pub const DEFAULT_LAST_FACTORY: &str = "1010324";
/// `$G_LF_ITEM` effective default (`_STARTUP` 43030).
pub const DEFAULT_LAST_ITEM: &str = "192450";
/// `$G_LF_VEHICLE` effective default (`_STARTUP` 43026).
pub const DEFAULT_LAST_VEHICLE: &str = "112084";
/// `$G_LF_PUBLIC` effective default (`_STARTUP` 43025).
pub const DEFAULT_LAST_PUBLIC: &str = "1010362";
/// `$G_GUI_W` (INILOAD 55252).
pub const MAIN_WINDOW_WIDTH: i32 = 1600;
/// `$G_GUI_H` (INILOAD 55253).
pub const MAIN_WINDOW_HEIGHT: i32 = 692;

/// Registry key `RegRead` uses on first run (55274).
pub const ANNO_REGISTRY_KEY: &str = r"HKEY_LOCAL_MACHINE\Software\WOW6432Node\Ubisoft\Anno 1800";
/// Registry value read from [`ANNO_REGISTRY_KEY`] (55274).
pub const ANNO_REGISTRY_VALUE: &str = "InstallDir";
/// New env override for the game folder (checked before the registry).
pub const GAME_PATH_ENV: &str = "MODTOOL_GAME_PATH";
/// New env override for the application root (checked before the exe dir).
pub const APP_ROOT_ENV: &str = "MODTOOL_APP_ROOT";
/// `$WEBURL` (38450), used by `SHOWVIDEO($WEBURL)` (65733) and
/// `$IDBUTTON_VIDEOS` (68334).
pub const WEBSITE_URL: &str = "https://annomodtool.wixsite.com/main";
/// Config file name inside the application root (55056, 55126).
pub const CONFIG_FILE_NAME: &str = "AssetEditor.ini";
/// Version/first-run marker file (39552).
pub const WELCOME_MARKER_FILE: &str = "no_welcome";
/// "Clear cache + models" flag consumed by `_STARTUP` (42997–43002, 65729).
pub const MODELS_FLAG_FILE: &str = "models";
/// Crash marker inside `Temp` (39553, 42958, 42987, 61318, 65746).
pub const APP_RUNNING_FILE: &str = "app_running";
/// Content written to `Temp\app_running` (42988): 16 ASCII bytes (`app is
/// running\r\n`), matching the observed `restart/state/app_running` (16 B).
pub const APP_RUNNING_CONTENT: &str = "app is running\r\n";
/// Line 2 of `no_welcome` (55002).
pub const WELCOME_HINT_GERMAN: &str = "Lösch mich, um die Willkommen-Seite wieder zu zeigen.";
/// Line 3 of `no_welcome` (55003).
pub const WELCOME_HINT_ENGLISH: &str = "Delete me to show welcome screen again.";
/// Intro mod directory name in the game `mods` folder (`INSTALLINTRO` 74486–74487, `UNINSTALLINTRO` 74492).
pub const INTRO_MOD_NAME: &str = "ModToolLogo";
/// Folder of the intro in older versions of the program, removed whenever the
/// intro is installed or removed (74485, 74491). The line in front does not
/// switch a mod off.
pub const INTRO_DISABLED_MOD_NAME: &str = "_ModToolLogo";
/// The intro switched off the mod loader's way: it loads no folder that
/// starts with "-".
pub const INTRO_SWITCHED_OFF_MOD_NAME: &str = "-ModToolLogo";
/// `$G_ASSETXML` (38961), without the leading separator.
pub const ASSET_XML_RELATIVE_PATH: &str = "data/config/export/main/asset/assets.xml";
/// Intro video path relative to the mod root / game root.
pub const INTRO_VIDEO_RELATIVE_PATH: &str = "data/ui/video/intro_vid.bik";
/// Global start-options mod name (65052, 65349).
pub const GLOBAL_START_MOD_NAME: &str = "0GlobalStart";
/// Global settings mod name whose `MaxGoodTransferAmount` limits cargo
/// (65054–65056).
pub const GLOBAL_SETTINGS_MOD_NAME: &str = "0Global";
/// `modtool.tag` content written for `0GlobalStart` (65351–65354).
pub const GLOBAL_START_TAG: &str = "[ModTool]\r\nStartOptions\r\n";
/// Number of cargo slots in `CREATEGLOBALGUI` (65153–65163).
pub const GLOBAL_CARGO_SLOTS: usize = 8;
/// Safety cap on the number of `MAXSLOT` chunks one cargo amount may be
/// split into (65013–65017). The original loop had no bound, so a malicious
/// `Amount` could allocate unbounded memory; larger amounts are skipped with
/// a warning by [`update_global`].
pub const GLOBAL_MAX_CARGO_CHUNKS: u32 = 1024;
/// Default `MAXSLOT` when `0Global` is absent or reports zero (65053, 65056).
pub const GLOBAL_DEFAULT_MAX_SLOT: u32 = 50;
/// `CREATEGLOBALGUI` easy starting funds default (65087).
pub const GLOBAL_FUNDS_EASY_DEFAULT: u32 = 75_000;
/// `CREATEGLOBALGUI` medium starting funds default (65098).
pub const GLOBAL_FUNDS_MEDIUM_DEFAULT: u32 = 50_000;
/// `CREATEGLOBALGUI` hard starting funds default (65109).
pub const GLOBAL_FUNDS_HARD_DEFAULT: u32 = 25_000;
/// Cargo GUIDs of the default flagship row (64947, 64951, 64955).
pub const GLOBAL_DEFAULT_CARGO: [(&str, u32); 3] =
    [("1010196", 50), ("1010218", 10), ("1010221", 10)];
/// `GT("Install MOD?")` prompt text (58845).
pub const AUTO_INSTALL_QUESTION: &str = "Install MOD?";

/// Errors from settings, first-run, help, intro and maintenance operations.
///
/// The AutoIt code used `FileOpen` error codes and message boxes; the Rust
/// port returns structured errors so callers can decide how to present them.
#[derive(Debug, Error)]
pub enum SettingsError {
    /// Filesystem operation failed.
    #[error("I/O error at {path}: {source}")]
    Io {
        /// Path involved in the failed operation.
        path: PathBuf,
        /// Underlying OS error.
        #[source]
        source: io::Error,
    },
    /// Text cannot be encoded in the requested legacy encoding.
    #[error("character {character:?} cannot be encoded as {encoding}")]
    Encode {
        /// Encoding that was requested.
        encoding: TextEncoding,
        /// First character that cannot be represented.
        character: char,
    },
    /// A base GUID value is outside the supported range.
    #[error("base GUID {0} is outside 1400000000..=2100000000")]
    BaseGuidOutOfRange(u32),
    /// A base GUID input string is not a valid 10-digit GUID in range.
    #[error("invalid base GUID input {0:?}")]
    InvalidBaseGuid(String),
    /// The first-run dialog cannot start with the current input.
    #[error("cannot start: {0}")]
    FirstRunInvalid(String),
    /// The intro mod source tree is missing or incomplete.
    #[error("intro mod source is missing or incomplete: {0}")]
    IntroSourceMissing(PathBuf),
    /// Destructive operations refuse to recurse through a symlink/reparse
    /// point; this is returned for filesystem entries that change type while
    /// being processed.
    #[error("filesystem entry changed or is an unsupported link: {0}")]
    UnsafeEntry(PathBuf),
    /// An operation refused to write inside the read-only shipped
    /// `ModTool_5.5/` distribution tree.
    #[error("refusing to modify the read-only shipped ModTool_5.5 tree: {0}")]
    ShippedTree(PathBuf),
    /// A GUID-manager backend operation failed.
    #[error("GUID manager error: {0}")]
    Guid(#[from] crate::guid::GuidManagerError),
    /// A mod-manager backend operation failed.
    #[error("mod manager error: {0}")]
    ModManager(#[from] crate::modmanager::ModManagerError),
    /// A build-menu backend operation failed.
    #[error("build-menu error: {0}")]
    BuildMenu(#[from] crate::buildmenu::BuildMenuError),
}

fn io_error(path: &Path, source: io::Error) -> SettingsError {
    SettingsError::Io {
        path: path.to_path_buf(),
        source,
    }
}

fn atomic_write(path: &Path, bytes: &[u8]) -> Result<(), SettingsError> {
    modtool_core::files::atomic_write(path, bytes).map_err(|source| io_error(path, source))
}

/// Remove a path without following symlinks: a symlink is removed itself,
/// directories are removed recursively, files are deleted. Returns `true`
/// when something existed and was removed.
fn remove_tree(path: &Path) -> Result<bool, SettingsError> {
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(source) => return Err(io_error(path, source)),
    };
    let file_type = metadata.file_type();
    if file_type.is_symlink() {
        // Remove the link, never the target. On Windows a directory symlink
        // may require remove_dir; try the file operation first.
        if fs::remove_file(path).is_err() {
            fs::remove_dir(path).map_err(|source| io_error(path, source))?;
        }
        return Ok(true);
    }
    if file_type.is_dir() {
        fs::remove_dir_all(path).map_err(|source| io_error(path, source))?;
    } else {
        fs::remove_file(path).map_err(|source| io_error(path, source))?;
    }
    Ok(true)
}

/// Copy a directory tree without following symlinks. Existing files are
/// overwritten; files only present in the destination are left alone,
/// matching `DirCopy(..., 1)`.
fn copy_tree(source: &Path, destination: &Path) -> Result<(), SettingsError> {
    let metadata = fs::symlink_metadata(source).map_err(|error| io_error(source, error))?;
    if metadata.file_type().is_symlink() || !metadata.is_dir() {
        return Err(SettingsError::UnsafeEntry(source.to_path_buf()));
    }
    if let Ok(existing) = fs::symlink_metadata(destination)
        && existing.file_type().is_symlink()
    {
        return Err(SettingsError::UnsafeEntry(destination.to_path_buf()));
    }
    fs::create_dir_all(destination).map_err(|error| io_error(destination, error))?;
    let mut entries: Vec<_> = fs::read_dir(source)
        .map_err(|error| io_error(source, error))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| io_error(source, error))?;
    entries.sort_by_cached_key(|entry| {
        modtool_core::files::windows_order_key(&entry.file_name().to_string_lossy())
    });
    for entry in entries {
        let from = entry.path();
        let to = destination.join(entry.file_name());
        let metadata = fs::symlink_metadata(&from).map_err(|error| io_error(&from, error))?;
        if metadata.file_type().is_symlink() {
            return Err(SettingsError::UnsafeEntry(from));
        }
        if let Ok(existing) = fs::symlink_metadata(&to)
            && existing.file_type().is_symlink()
        {
            return Err(SettingsError::UnsafeEntry(to));
        }
        if metadata.is_dir() {
            copy_tree(&from, &to)?;
        } else {
            fs::copy(&from, &to).map_err(|error| io_error(&to, error))?;
        }
    }
    Ok(())
}

/// Format a GUID as its canonical 10-digit decimal string.
fn guid_text(guid: u32) -> String {
    guid.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copy_tree_visits_entries_in_windows_order() {
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("source");
        let destination = temp.path().join("destination");
        let names = ["-m", "1", "a", "B1", "b10", "b9", "k", "_u"];
        fs::create_dir_all(&source).unwrap();
        fs::create_dir_all(&destination).unwrap();
        for name in names {
            fs::create_dir(source.join(name)).unwrap();
        }
        for name in ["a", "B1", "b10", "b9", "k", "_u"] {
            fs::write(destination.join(name), b"block").unwrap();
        }
        let error = copy_tree(&source, &destination).unwrap_err();
        let expected = destination.join("a");
        match error {
            SettingsError::Io { path, .. } => assert_eq!(path, expected),
            other => panic!("unexpected error: {other:?}"),
        }
    }
}
