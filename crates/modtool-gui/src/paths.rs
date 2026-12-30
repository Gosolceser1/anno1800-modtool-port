//! Folders shared by every editor and tool: one settings folder, one
//! `new_mods` folder (`$GGTARGET`) and one game `mods` folder
//! (`$GGANNOPATH\\mods`).

use std::path::{Path, PathBuf};

use modtool_features::settings::{Settings, is_valid_game_folder};

use crate::resources::Resources;
use crate::settings_ui::settings_app_root;

/// Folder name below `%LOCALAPPDATA%` for settings and working files.
const USER_DATA_DIR: &str = "ModTool 5.5";

/// Whether this process is a test: tests must never reach the user's game
/// folder or settings. Covers unit tests, offscreen runs and Cargo integration
/// tests (their executables are in a `deps` folder).
pub fn is_test_run() -> bool {
    cfg!(test)
        || std::env::var_os("MODTOOL_OFFSCREEN_UI").is_some()
        || std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(|dir| dir.ends_with("deps")))
            .unwrap_or(false)
}

/// `%LOCALAPPDATA%\\ModTool 5.5`.
pub fn user_data_dir() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .filter(|value| !value.is_empty())
        .map(|value| PathBuf::from(value).join(USER_DATA_DIR))
}

/// Game folder from `AssetEditor.ini` in `settings_root`, once the user has
/// set up a real Anno 1800 folder.
fn configured_game_dir(settings_root: &Path) -> Option<PathBuf> {
    let load = Settings::load(settings_root).ok()?;
    (load.report.existed && is_valid_game_folder(&load.settings.game_path))
        .then_some(load.settings.game_path)
}

fn game_dir_for(settings_root: &Path, test_run: bool) -> PathBuf {
    let configured = if test_run {
        None
    } else {
        configured_game_dir(settings_root)
    };
    configured.unwrap_or_else(|| settings_root.join("mod-tools").join("anno"))
}

/// Anno 1800 folder used by every tool (`$GGANNOPATH`). Until a valid game
/// folder is configured this is a private folder below the settings folder.
pub fn game_dir(resources: &Resources) -> PathBuf {
    game_dir_for(&settings_app_root(resources), is_test_run())
}

/// `$GGANNOPATH\\mods`: exports install here and the mod tools manage it.
pub fn game_mods_dir(resources: &Resources) -> PathBuf {
    game_dir(resources).join("mods")
}

/// Where an export installs its mod. `None` until a valid game folder is
/// configured, so the export dialog does not claim the game has the mod.
pub fn install_dir(resources: &Resources) -> Option<PathBuf> {
    (is_test_run() || configured_game_dir(&settings_app_root(resources)).is_some())
        .then(|| game_mods_dir(resources))
}

/// `$GGTARGET`: where exports are written and the mod tools read them.
pub fn new_mods_dir(resources: &Resources) -> PathBuf {
    settings_app_root(resources).join("new_mods")
}

/// Copy the mod folder `source` to `target_dir/name`, replacing an existing
/// one only after the copy is complete, so a failure keeps the old mod.
pub fn replace_mod(source: &Path, target_dir: &Path, name: &str) -> Result<PathBuf, String> {
    let target = target_dir.join(name);
    let fail = |error: std::io::Error| format!("cannot write {}: {error}", target.display());
    std::fs::create_dir_all(target_dir).map_err(fail)?;
    // Both folders sit next to the target, so the swap is a plain rename.
    let staging = tempfile::Builder::new()
        .prefix(".modtool-stage")
        .tempdir_in(target_dir)
        .map_err(fail)?;
    let new = staging.path().join("new");
    copy_tree(source, &new).map_err(fail)?;
    let old = staging.path().join("old");
    let had_old = target.exists();
    if had_old {
        std::fs::rename(&target, &old).map_err(fail)?;
    }
    if let Err(error) = std::fs::rename(&new, &target) {
        if had_old && std::fs::rename(&old, &target).is_err() {
            // Never delete the only remaining copy of the old mod.
            let kept = staging.keep();
            return Err(format!(
                "{}; the previous version is in {}",
                fail(error),
                kept.join("old").display()
            ));
        }
        return Err(fail(error));
    }
    Ok(target)
}

fn copy_tree(source: &Path, target: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(target)?;
    for entry in std::fs::read_dir(source)? {
        let entry = entry?;
        let destination = target.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_tree(&entry.path(), &destination)?;
        } else {
            std::fs::copy(entry.path(), destination)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn configured_root(dir: &Path) -> PathBuf {
        let game = dir.join("game");
        fs::create_dir_all(game.join("maindata")).unwrap();
        fs::write(game.join("maindata/data0.rda"), b"x").unwrap();
        fs::write(
            dir.join("AssetEditor.ini"),
            format!("[AssetEditor]\r\ngamepath={}\r\n", game.display()),
        )
        .unwrap();
        game
    }

    #[test]
    fn game_folder_needs_a_valid_configuration_and_no_test_run() {
        let dir = tempfile::tempdir().unwrap();
        let sandbox = dir.path().join("mod-tools").join("anno");
        assert_eq!(game_dir_for(dir.path(), false), sandbox);
        let game = configured_root(dir.path());
        assert_eq!(game_dir_for(dir.path(), false), game);
        assert_eq!(game_dir_for(dir.path(), true), sandbox);
        fs::remove_file(game.join("maindata/data0.rda")).unwrap();
        assert_eq!(game_dir_for(dir.path(), false), sandbox);
        assert!(is_test_run());
    }

    #[test]
    fn replace_mod_keeps_the_old_mod_when_the_copy_fails() {
        let dir = tempfile::tempdir().unwrap();
        let mods = dir.path().join("mods");
        fs::create_dir_all(mods.join("_a")).unwrap();
        fs::write(mods.join("_a/old.txt"), b"old").unwrap();
        assert!(replace_mod(&dir.path().join("missing"), &mods, "_a").is_err());
        assert!(mods.join("_a/old.txt").is_file());

        let source = dir.path().join("source");
        fs::create_dir_all(&source).unwrap();
        fs::write(source.join("new.txt"), b"new").unwrap();
        replace_mod(&source, &mods, "_a").unwrap();
        assert!(mods.join("_a/new.txt").is_file());
        assert!(!mods.join("_a/old.txt").exists());
        assert_eq!(fs::read_dir(&mods).unwrap().count(), 1, "no leftovers");
    }
}
