//! World maps of other mods (`CHECKALIENSESSIONS`).

use super::*;

/// `CHECKALIENSESSIONS` (source 76808–76831), detection half: list mod folders
/// (other than `[Sessions] ModTool`) that ship a `world_map_01.fc`, ignoring
/// folders already disabled with `-`/`.` prefixes.
///
/// The GUI asks the "Mandatory step" question when this list is non-empty and
/// then calls [`disable_alien_sessions`]. A missing `mods` directory yields an
/// empty list instead of a hard error.
pub fn find_alien_sessions(layout: &WorldMapLayout) -> Result<Vec<String>, WorldMapError> {
    let mods_dir = layout.mods_dir();
    if !mods_dir.is_dir() {
        return Ok(Vec::new());
    }
    let fc_relative = Path::new(WORLD_MAP_DIR_REL).join(WORLD_MAP_FC);
    let mut sessions = Vec::new();
    for entry in fs::read_dir(&mods_dir).map_err(|source| io_error(&mods_dir, source))? {
        let entry = entry.map_err(|source| io_error(&mods_dir, source))?;
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        if name.starts_with('-') || name.starts_with('.') || name == SESSIONS_MOD_FOLDER {
            continue;
        }
        if path.join(&fc_relative).is_file() {
            sessions.push(name);
        }
    }
    sessions.sort_by_cached_key(|name| modtool_core::files::windows_order_key(name));
    Ok(sessions)
}

/// Result of [`disable_alien_sessions`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DisableAlienReport {
    /// `(old name, new name)` for every renamed mod folder.
    pub moved: Vec<(String, String)>,
    /// Mods that were listed but had no session maps (left untouched).
    pub skipped_without_session_maps: Vec<String>,
    /// Non-fatal problems.
    pub warnings: Vec<String>,
}

fn validate_mod_folder_name(name: &str) -> Result<(), WorldMapError> {
    if name.is_empty()
        || name == "."
        || name == ".."
        || name == SESSIONS_MOD_FOLDER
        || name.contains('/')
        || name.contains('\\')
        || name.contains(':')
        || name.contains('\0')
    {
        return Err(WorldMapError::Invalid(format!(
            "invalid mod folder name: {name:?}"
        )));
    }
    Ok(())
}

/// `CHECKALIENSESSIONS` (source 76808–76831), action half: disable other
/// session mods by renaming them to `-<name>` after the user confirmed.
///
/// A mod is only renamed when `data/sessions/maps/<subfolder>/*.a7t*` exists,
/// matching the original nested loops. The original called `DirMove` inside the
/// innermost file loop; the port moves once. If `-<name>` already exists, the
/// next free `-<name>.<NNNN>` suffix is used so no other mod is overwritten.
pub fn disable_alien_sessions(
    layout: &WorldMapLayout,
    sessions: &[String],
) -> Result<DisableAlienReport, WorldMapError> {
    let mods_dir = layout.mods_dir();
    let mut report = DisableAlienReport::default();
    for name in sessions {
        validate_mod_folder_name(name)?;
        let source = mods_dir.join(name);
        if !source.is_dir() {
            report
                .warnings
                .push(format!("listed mod folder no longer exists: {name}"));
            continue;
        }
        let maps_dir = source.join(SESSIONS_MAPS_REL);
        let mut has_session_maps = false;
        if maps_dir.is_dir() {
            'outer: for map_entry in
                fs::read_dir(&maps_dir).map_err(|source| io_error(&maps_dir, source))?
            {
                let map_entry = map_entry.map_err(|source| io_error(&maps_dir, source))?;
                let map_path = map_entry.path();
                if !map_path.is_dir() {
                    continue;
                }
                for file_entry in
                    fs::read_dir(&map_path).map_err(|source| io_error(&map_path, source))?
                {
                    let file_entry = file_entry.map_err(|source| io_error(&map_path, source))?;
                    let file_name = file_entry.file_name();
                    let file_name = file_name.to_string_lossy();
                    let lower = file_name.to_ascii_lowercase();
                    if modtool_core::files::is_file(&file_entry) && lower.contains(".a7t") {
                        has_session_maps = true;
                        break 'outer;
                    }
                }
            }
        }
        if !has_session_maps {
            report.skipped_without_session_maps.push(name.clone());
            continue;
        }
        let mut destination_name = format!("-{name}");
        let mut counter = 1u32;
        while mods_dir.join(&destination_name).exists() {
            destination_name = format!("-{name}.{counter:04}");
            counter += 1;
            if counter > 9999 {
                return Err(WorldMapError::Invalid(format!(
                    "no free disabled-folder name for {name}"
                )));
            }
        }
        let destination = mods_dir.join(&destination_name);
        fs::rename(&source, &destination).map_err(|error| io_error(&source, error))?;
        report.moved.push((name.clone(), destination_name));
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn find_alien_sessions_lists_in_windows_order() {
        let temp = tempfile::tempdir().unwrap();
        let game = temp.path().join("game");
        let app = temp.path().join("app");
        std::fs::create_dir_all(app.join("res/Sessions")).unwrap();
        let layout = WorldMapLayout::new(&game, &app);
        let mods = layout.mods_dir();
        std::fs::create_dir_all(&mods).unwrap();
        let names = ["-m", "1", "a", "B1", "b10", "b9", "k", "_u"];
        for name in names {
            let dir = mods.join(name);
            let fc = dir.join(WORLD_MAP_DIR_REL).join(WORLD_MAP_FC);
            std::fs::create_dir_all(fc.parent().unwrap()).unwrap();
            std::fs::write(fc, b"x").unwrap();
        }
        let actual = find_alien_sessions(&layout).unwrap();
        let expected: Vec<String> = ["1", "a", "B1", "b10", "b9", "k", "_u"]
            .iter()
            .map(|name| (*name).to_owned())
            .collect();
        assert_eq!(actual, expected);
    }
}
