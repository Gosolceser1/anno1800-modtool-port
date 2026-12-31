//! Finds the file of an object by its number.
//!
//! The files in `EditorFiles` are called `<number> [<name>].xml`, those of a
//! mod `<number> [<name>_MOD].xml`.

use std::fs;
use std::path::{Path, PathBuf};

/// Whether a file of this name belongs to a mod.
pub fn is_mod_file(name: &str) -> bool {
    name.contains("_MOD].xml")
}

/// `FILENAMEFROMID` (48385) for one folder: the file of the game, or the one
/// of a mod when that is preferred or there is no other.
pub fn find_by_id(folder: &Path, id: &str, prefer_mods: bool) -> Option<PathBuf> {
    let id = id.trim();
    if id.is_empty() {
        return None;
    }
    let belongs = |name: &str| {
        name.strip_prefix(id)
            .is_some_and(|rest| rest.starts_with(' ') || rest.eq_ignore_ascii_case(".xml"))
    };
    choose(folder, belongs, prefer_mods)
}

/// The object `id` as the installed game has it, or the file `shipped` with ModTool, which is
/// from 2022. The original always takes that one, so that a mod turns the object back (69924,
/// 69937).
pub fn newest(editor_files: &Path, id: &str, shipped: &Path) -> PathBuf {
    find_by_id(&editor_files.join("_tAll"), id, false)
        .filter(|path| !is_mod_file(&path.to_string_lossy()))
        .unwrap_or_else(|| shipped.to_owned())
}

/// `FILENAMEWILD` (48414): as [`find_by_id`] for everything that begins with
/// `start`; `everything` is `EditorFiles\_tAll`, which is searched afterwards.
pub fn find_by_start(
    folder: &Path,
    start: &str,
    everything: &Path,
    prefer_mods: bool,
) -> Option<PathBuf> {
    if start.is_empty() {
        return None;
    }
    [folder, everything]
        .iter()
        .find_map(|folder| choose(folder, |name| name.starts_with(start), prefer_mods))
}

/// Empty files are left over from a broken save and do not count.
fn choose(folder: &Path, belongs: impl Fn(&str) -> bool, prefer_mods: bool) -> Option<PathBuf> {
    let mut names: Vec<String> = fs::read_dir(folder)
        .ok()?
        .flatten()
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| belongs(name))
        .filter(|name| {
            fs::metadata(folder.join(name)).is_ok_and(|data| data.is_file() && data.len() > 0)
        })
        .collect();
    names.sort_by_key(|name| (is_mod_file(name) != prefer_mods, name.to_lowercase()));
    names.first().map(|name| folder.join(name))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn name(path: Option<PathBuf>) -> String {
        path.and_then(|path| Some(path.file_name()?.to_string_lossy().into_owned()))
            .unwrap_or_default()
    }

    #[test]
    fn game_and_mod_files() {
        let home = tempfile::tempdir().unwrap();
        let all = home.path().join("_tAll");
        let triggers = home.path().join("Trigger");
        for folder in [&all, &triggers] {
            fs::create_dir(folder).unwrap();
        }
        for file in [
            "10 [Bread].xml",
            "10 [Bakery_MOD].xml",
            "100 [Beer].xml",
            "20 [Only_MOD].xml",
            "30.xml",
        ] {
            fs::write(all.join(file), "x").unwrap();
        }
        fs::write(all.join("40 [Empty].xml"), "").unwrap();
        fs::write(triggers.join("50 [Trigger].xml"), "x").unwrap();

        assert_eq!(name(find_by_id(&all, "10", false)), "10 [Bread].xml");
        assert_eq!(name(find_by_id(&all, "10", true)), "10 [Bakery_MOD].xml");
        assert_eq!(name(find_by_id(&all, "20", false)), "20 [Only_MOD].xml");
        let shipped = Path::new("shipped.xml");
        let newest = |id| name(Some(newest(home.path(), id, shipped)));
        assert_eq!(newest("10"), "10 [Bread].xml");
        assert_eq!(newest("20"), "shipped.xml", "not the one of a mod");
        assert_eq!(newest("21"), "shipped.xml");
        assert_eq!(name(find_by_id(&all, "100", true)), "100 [Beer].xml");
        assert_eq!(name(find_by_id(&all, "30", false)), "30.xml");
        assert_eq!(find_by_id(&all, "1", false), None);
        assert_eq!(find_by_id(&all, "40", false), None);
        assert_eq!(find_by_id(&all, "", false), None);
        let trigger = |start| name(find_by_start(&triggers, start, &all, false));
        assert_eq!(trigger("50"), "50 [Trigger].xml");
        assert_eq!(trigger("100"), "100 [Beer].xml");
    }
}
