//! Folders shared by every editor and tool: one settings folder, one
//! `new_mods` folder (`$GGTARGET`) and one game `mods` folder
//! (`$GGANNOPATH\\mods`).

use std::path::{Path, PathBuf};

use modtool_anno::progress::parallel;
use modtool_features::settings::{APP_ROOT_ENV, Settings, is_valid_game_folder};

use crate::resources::Resources;

/// Folder name below `%LOCALAPPDATA%` for settings and working files.
const USER_DATA_DIR: &str = "ModTool 5.5";

/// Whether this process is a test or was started by Cargo: those must never
/// reach the user's game folder or settings. Cargo sets `CARGO_MANIFEST_DIR`
/// for every test and `cargo run`; an installed program does not have it.
pub fn is_test_run() -> bool {
    cfg!(test)
        || std::env::var_os("MODTOOL_OFFSCREEN_UI").is_some()
        || std::env::var_os("CARGO_MANIFEST_DIR").is_some()
        || is_test_program()
}

/// Whether this program is a test (not the application, also under `cargo run`).
pub(crate) fn is_test_program() -> bool {
    std::env::current_exe().is_ok_and(|program| is_test_name(&program))
}

/// Cargo names test programs `<test>-<16 hex digits>`, also when they are
/// started without Cargo.
fn is_test_name(program: &Path) -> bool {
    program
        .file_stem()
        .and_then(|stem| stem.to_str())
        .and_then(|stem| stem.rsplit_once('-'))
        .is_some_and(|(_, hash)| {
            hash.len() == 16 && hash.bytes().all(|byte| byte.is_ascii_hexdigit())
        })
}

/// Whether this run works in a home folder of its own: the installed program,
/// or a test that sets `MODTOOL_APP_ROOT`.
pub(crate) fn uses_home() -> bool {
    !is_test_run() || std::env::var_os("MODTOOL_APP_ROOT").is_some()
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
    game_dir_for(&home(resources), is_test_run())
}

/// `$GGANNOPATH\\mods`: exports install here and the mod tools manage it.
pub fn game_mods_dir(resources: &Resources) -> PathBuf {
    game_dir(resources).join("mods")
}

/// Where an export installs its mod. `None` until a valid game folder is
/// configured, so the export dialog does not claim the game has the mod.
pub fn install_dir(resources: &Resources) -> Option<PathBuf> {
    (is_test_run() || configured_game_dir(&home(resources)).is_some())
        .then(|| game_mods_dir(resources))
}

/// `$GGTARGET`: where exports are written and the mod tools read them.
pub fn new_mods_dir(resources: &Resources) -> PathBuf {
    home(resources).join("new_mods")
}

/// The writable ModTool folder (`@ScriptDir`): settings, `Temp`, `EditorFiles`,
/// `new_mods`, `modgraphics` and `source_xml`. The shipped folder stays
/// read-only and provides `res`, `bin` and `html`.
///
/// `MODTOOL_APP_ROOT`, else `%LOCALAPPDATA%\\ModTool 5.5`; tests use the
/// workspace's `target` folder. Settings that an older version saved there stay
/// in use.
pub fn home(resources: &Resources) -> PathBuf {
    if let Ok(root) = std::env::var(APP_ROOT_ENV)
        && !root.trim().is_empty()
    {
        return PathBuf::from(root.trim());
    }
    let workspace = resources
        .workspace_root
        .as_ref()
        .map(|root| root.join("target/tmp/settings-app"));
    if !is_test_run() {
        let old = workspace
            .clone()
            .filter(|folder| folder.join("AssetEditor.ini").is_file());
        if let Some(folder) = old.or_else(user_data_dir) {
            return folder;
        }
    }
    workspace.unwrap_or_else(|| std::env::temp_dir().join("modtool-settings-app"))
}

/// Marker for a complete copy of the shipped working files.
const HOME_READY: &str = "EditorFiles/.seeded";

/// `EditorFiles` of the home folder, once [`prepare_home`] has filled it.
pub(crate) fn home_editor_files(resources: &Resources) -> Option<PathBuf> {
    let home = home(resources);
    home.join(HOME_READY)
        .is_file()
        .then(|| home.join("EditorFiles"))
}

/// First start: copy the shipped files that ModTool changes while it runs into
/// the home folder. The marker is written last, so an interrupted copy is
/// repeated. Existing files are never replaced. `status` gets the percentage.
pub(crate) fn prepare_home(
    home: &Path,
    resources: &Resources,
    mut status: impl FnMut(usize),
) -> Result<(), String> {
    let marker = home.join(HOME_READY);
    let Some(shipped) = resources.modtool_dir.as_ref().filter(|_| !marker.is_file()) else {
        return Ok(());
    };
    let failed = |path: &Path, error: std::io::Error| format!("{}: {error}", path.display());
    let mut files = Vec::new();
    for relative in [
        "EditorFiles",
        "local",
        "res/BonusMods",
        "bin/assetsplit.txt",
        "bin/assetsplit.Backup",
        "bin/used_templates.txt",
    ] {
        missing_files(&shipped.join(relative), &home.join(relative), &mut files)
            .map_err(|error| failed(&shipped.join(relative), error))?;
    }
    let copied = parallel(
        &files,
        |done| status(100 * done / files.len().max(1)),
        |(source, target)| std::fs::copy(source, target).map_err(|error| failed(target, error)),
    );
    copied.into_iter().collect::<Result<Vec<_>, _>>()?;
    for folder in ["Temp", "new_mods", "new_mods_packages", "modgraphics"] {
        let folder = home.join(folder);
        std::fs::create_dir_all(&folder).map_err(|error| failed(&folder, error))?;
    }
    std::fs::write(&marker, "").map_err(|error| failed(&marker, error))
}

/// Create the folders of `target` and list the files it does not have yet.
fn missing_files(
    source: &Path,
    target: &Path,
    files: &mut Vec<(PathBuf, PathBuf)>,
) -> std::io::Result<()> {
    if source.is_dir() {
        std::fs::create_dir_all(target)?;
        for entry in std::fs::read_dir(source)? {
            let entry = entry?;
            missing_files(&entry.path(), &target.join(entry.file_name()), files)?;
        }
    } else if source.is_file() && !target.exists() {
        if let Some(folder) = target.parent() {
            std::fs::create_dir_all(folder)?;
        }
        files.push((source.to_owned(), target.to_owned()));
    }
    Ok(())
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

/// Copy a folder and replace the files that `target` already has.
pub(crate) fn copy_tree(source: &Path, target: &Path) -> std::io::Result<()> {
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
    fn test_programs_are_recognised_without_cargo() {
        assert!(is_test_name(Path::new("x/quickload-96f27910d3abf973.exe")));
        assert!(!is_test_name(Path::new("x/modtool-gui.exe")));
        assert!(!is_test_name(Path::new("x/ModTool-5.5.exe")));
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
