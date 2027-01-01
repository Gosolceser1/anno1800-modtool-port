//! Finds the file of an object by its number.
//!
//! The files in `EditorFiles` are called `<number> [<name>].xml`, those of a
//! mod `<number> [<name>_MOD].xml`.

use std::fs;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::ptr::null;

use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
use windows_sys::Win32::Storage::FileSystem::{
    FindClose, FindExInfoBasic, FindExSearchNameMatch, FindFirstFileExW, FindNextFileW,
    WIN32_FIND_DATAW,
};

/// Whether a file of this name belongs to a mod: `StringInStr($NEXT, "_MOD].xml")`
/// (48404, 48432), which does not look at the case.
pub fn is_mod_file(name: &str) -> bool {
    name.to_ascii_lowercase().contains("_mod].xml")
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
    choose(folder, id, belongs, prefer_mods)
}

/// The object `id` as the installed game has it, or the file `shipped` with ModTool, which is
/// from 2022. The original always takes that one, so that a mod turns the object back (69924,
/// 69937).
pub fn newest(editor_files: &Path, id: &str, shipped: &Path) -> PathBuf {
    find_by_id(&editor_files.join("_tAll"), id, false)
        .filter(|path| !is_mod_file(&path.to_string_lossy()))
        .unwrap_or_else(|| shipped.to_owned())
}

/// [`find_by_id`] in `folder` and then in `everything`, which is `EditorFiles\_tAll`: what
/// `FILENAMEWILD` (48414) is called for with a number. The original looks for `<number>*`
/// there (48418), so a number that has no file was "found" in the file of a longer number
/// that begins with the same figures.
pub fn find_by_id_or_in(
    folder: &Path,
    id: &str,
    everything: &Path,
    prefer_mods: bool,
) -> Option<PathBuf> {
    [folder, everything]
        .iter()
        .find_map(|folder| find_by_id(folder, id, prefer_mods))
}

/// `FILENAMEWILD` (48414) for the start of a file name: as [`find_by_id`] for everything
/// that begins with `start`; `everything` is `EditorFiles\_tAll`, which is searched
/// afterwards. For a number use [`find_by_id_or_in`].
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
        .find_map(|folder| choose(folder, start, |name| name.starts_with(start), prefer_mods))
}

/// Empty files are left over from a broken save and do not count.
fn choose(
    folder: &Path,
    start: &str,
    belongs: impl Fn(&str) -> bool,
    prefer_mods: bool,
) -> Option<PathBuf> {
    let mut names: Vec<String> = names_starting_with(folder, start)
        .into_iter()
        .filter(|name| belongs(name))
        .filter(|name| {
            fs::metadata(folder.join(name)).is_ok_and(|data| data.is_file() && data.len() > 0)
        })
        .collect();
    // Of several the first in the order Windows keeps the folder in, as the original's
    // `FileFindFirstFile` finds it.
    names.sort_by_cached_key(|name| {
        (
            is_mod_file(name) != prefer_mods,
            modtool_core::files::windows_order_key(name),
        )
    });
    names.first().map(|name| folder.join(name))
}

/// The names in `folder` that begin with `start`, in any case. Windows looks
/// them up in the sorted folder; reading all 12,000 names takes 200 times as
/// long.
pub fn names_starting_with(folder: &Path, start: &str) -> Vec<String> {
    // The search has wildcards, a file name cannot contain them.
    if start.contains(['*', '?', '<', '>', '"', '/', '\\', ':', '|', '\0']) {
        return Vec::new();
    }
    let pattern: Vec<u16> = folder
        .join(format!("{start}*"))
        .as_os_str()
        .encode_wide()
        .chain([0])
        .collect();
    let mut names = Vec::new();
    unsafe {
        let mut found: WIN32_FIND_DATAW = std::mem::zeroed();
        let search = FindFirstFileExW(
            pattern.as_ptr(),
            FindExInfoBasic,
            (&raw mut found).cast(),
            FindExSearchNameMatch,
            null(),
            0,
        );
        if search == INVALID_HANDLE_VALUE {
            return names;
        }
        loop {
            let name = &found.cFileName;
            let length = name.iter().position(|&unit| unit == 0);
            names.extend(String::from_utf16(&name[..length.unwrap_or(name.len())]));
            if FindNextFileW(search, &mut found) == 0 {
                break;
            }
        }
        FindClose(search);
    }
    names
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

    /// `StringInStr($NEXT, "_MOD].xml")` (48404, 48432) does not look at the case.
    #[test]
    fn a_mod_file_is_one_in_any_case() {
        assert!(is_mod_file("10 [Bakery_MOD].xml"));
        assert!(is_mod_file("10 [Bakery_mod].XML"));
        assert!(!is_mod_file("10 [Bread].xml"));
        assert!(!is_mod_file("10 [Model].xml"));
    }

    /// Of two files of one number the first in the order Windows keeps a folder in is taken,
    /// as `FileFindFirstFile` gives it (48392, 48419): names compared in capitals, so `B`
    /// comes before `]`. The two files of 131764 that ship in `TradeContractFeature` are
    /// such a pair.
    #[test]
    fn of_two_files_of_one_number_the_first_in_windows_order_is_taken() {
        let home = tempfile::tempdir().unwrap();
        for file in [
            "131764 [TradeContractFeature].xml",
            "131764 [TradeContractFeatureBonus].xml",
        ] {
            fs::write(home.path().join(file), "x").unwrap();
        }
        assert_eq!(
            name(find_by_id(home.path(), "131764", false)),
            "131764 [TradeContractFeatureBonus].xml"
        );
    }
}
