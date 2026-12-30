//! The lists of installed and own mods.

use super::*;

/// One row of the mod-manager lists: folder name plus `GETMODTYPE` result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModEntry {
    /// Immediate folder name in the scanned root.
    pub folder_name: String,
    /// Classification of the folder.
    pub info: ModTypeInfo,
}

/// `REFRESHMODMANLISTS($MODE = 0, $ROOT = "")` result. Each list is `Some`
/// exactly when the corresponding mode runs.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ModManagerLists {
    /// Active Anno mods in `<anno>/mods` (folders without leading `.`/`-`);
    /// filled for modes `0` and `1`.
    pub active: Option<Vec<ModEntry>>,
    /// Inactive Anno mods in `<anno>/mods` (`-*` folders); filled for modes
    /// `0` and `2`.
    pub passive: Option<Vec<ModEntry>>,
    /// Source mods in `$ROOT` (all folders); filled for mode `3` with a
    /// non-empty root.
    pub source: Option<Vec<ModEntry>>,
}

fn entries_for(base_dir: &Path, names: Vec<String>, modtool_first: bool) -> Vec<ModEntry> {
    names
        .into_iter()
        .filter_map(|folder_name| {
            let info = get_mod_type(base_dir, &folder_name, modtool_first).ok()?;
            Some(ModEntry { folder_name, info })
        })
        .collect()
}

/// `REFRESHMODMANLISTS($MODE = 0, $ROOT = "")` (64187–64237).
///
/// * `mode 0` — active and passive lists of `<anno_path>/mods`;
/// * `mode 1` — active list only (folders not starting with `.` or `-`);
/// * `mode 2` — passive list only (`-*` folders);
/// * `mode 3` — source list of `root` (all immediate folders) when `root` is
///   non-empty.
///
/// Folder names are sorted case-insensitively (AutoIt's list view sorting);
/// missing directories yield empty lists.
pub fn refresh_modman_lists(
    anno_path: &Path,
    root: Option<&Path>,
    mode: u8,
    modtool_first: bool,
) -> ModManagerLists {
    let mods_dir = anno_path.join("mods");
    let mut lists = ModManagerLists::default();

    if mode == 0 || mode == 1 {
        let names: Vec<String> = list_child_dirs(&mods_dir)
            .into_iter()
            .filter(|name| !name.starts_with('.') && !name.starts_with('-'))
            .collect();
        lists.active = Some(entries_for(&mods_dir, names, modtool_first));
    }
    if mode == 0 || mode == 2 {
        let names: Vec<String> = list_child_dirs(&mods_dir)
            .into_iter()
            .filter(|name| name.starts_with('-'))
            .collect();
        lists.passive = Some(entries_for(&mods_dir, names, modtool_first));
    }
    if mode == 3
        && let Some(root) = root.filter(|root| !root.as_os_str().is_empty())
    {
        let names = list_child_dirs(root);
        lists.source = Some(entries_for(root, names, modtool_first));
    }
    lists
}

/// `MODGETGUID($MODFOLDER)` (64238–64241):
/// `_XMLGETVALUEFILE(<mod>\data\config\export\main\asset\assets.xml,
/// "//Standard/GUID")`.
///
/// Returns every `Standard/GUID` text in document order. Missing or
/// unparseable files are [`ModManagerError::UnreadableXml`] (AutoIt returned
/// `-1`).
pub fn mod_get_guid(mod_folder: &Path) -> Result<Vec<String>, ModManagerError> {
    let path = assets_xml_in(mod_folder);
    let doc = read_xml_document(&path)?.ok_or(ModManagerError::UnreadableXml(path))?;
    Ok(all_standard_guids(&doc))
}

/// `MODFIND($MODROOT, $ID)` (47774–47787): folder names of `mod_root` whose
/// `assets.xml` first `//Values/Standard/GUID` equals `id` numerically
/// (`Int($ID) = Int($VAL[1])`).
///
/// Unreadable folders are skipped; the result is sorted.
pub fn mod_find(mod_root: &Path, id: &str) -> Vec<String> {
    let wanted = autoit_int(id);
    let mut found = Vec::new();
    for name in list_child_dirs(mod_root) {
        let path = assets_xml_in(&mod_root.join(&name));
        let Ok(Some(doc)) = read_xml_document(&path) else {
            continue;
        };
        if let Some(guid) = first_values_standard_guid(&doc)
            && autoit_int(&guid) == wanted
        {
            found.push(name);
        }
    }
    found
}

/// `$TYPE` switch of `GETANNOMODS($TYPE = 0)` (60219–60234).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AnnoModsFilter {
    /// `$TYPE = 0`: every entry (files and folders).
    All,
    /// `$TYPE = 1`: only entries with `<entry>/modtool.tag`.
    WithModToolTag,
    /// `$TYPE = 2`: only entries without `<entry>/modtool.tag`.
    WithoutModToolTag,
}

impl AnnoModsFilter {
    /// AutoIt `$TYPE` integer (`0`, `1`, `2`); `None` for other values.
    pub const fn autoit_type(self) -> i32 {
        match self {
            Self::All => 0,
            Self::WithModToolTag => 1,
            Self::WithoutModToolTag => 2,
        }
    }

    /// Parse the AutoIt `$TYPE` integer; unknown values return `None`.
    pub const fn from_autoit_type(value: i32) -> Option<Self> {
        match value {
            0 => Some(Self::All),
            1 => Some(Self::WithModToolTag),
            2 => Some(Self::WithoutModToolTag),
            _ => None,
        }
    }
}

fn anno_mod_has_tag(mods_dir: &Path, name: &str) -> bool {
    find_child_ci(&mods_dir.join(name), MODTOOL_TAG_FILE).is_some_and(|path| path.is_file())
}

/// `GETANNOMODS($TYPE = 0)` (60219–60234): names in `<anno_dir>/mods`
/// (`$GGANNOPATH & "\mods"`) whose first character is neither `.` nor `-`
/// (hidden/disabled mods skipped).
///
/// * `All` (`0`): every remaining entry (`__FILELISTTOARRAY` defaults to
///   files and folders; a plain file entry has no tag path and therefore only
///   appears in `All`/`WithoutModToolTag`);
/// * `WithModToolTag` (`1`): `<name>/modtool.tag` exists (case-insensitive,
///   as on Windows);
/// * `WithoutModToolTag` (`2`): `<name>/modtool.tag` does not exist.
///
/// Deviations: `_FILELISTTOARRAY` order is OS dependent in AutoIt; the port
/// sorts case-insensitively and skips symlinks/reparse entries (safe
/// behavior consistent with the rest of this module). No writes.
pub fn get_anno_mods(anno_dir: &Path, filter: AnnoModsFilter) -> Vec<String> {
    let mods_dir = anno_dir.join("mods");
    let mut names = list_child_entries(&mods_dir);
    names.retain(|name| !name.starts_with('.') && !name.starts_with('-'));
    match filter {
        AnnoModsFilter::All => {}
        AnnoModsFilter::WithModToolTag => {
            names.retain(|name| anno_mod_has_tag(&mods_dir, name));
        }
        AnnoModsFilter::WithoutModToolTag => {
            names.retain(|name| !anno_mod_has_tag(&mods_dir, name));
        }
    }
    names
}

/// Convenience `GETANNOMODS()` (`$TYPE = 0`): every non-hidden entry in
/// `<anno_dir>/mods` (60219–60234).
pub fn anno_mods(anno_dir: &Path) -> Vec<String> {
    get_anno_mods(anno_dir, AnnoModsFilter::All)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn helpers_match_autoit_semantics() {
        assert_eq!(sorter(true), "_");
        assert_eq!(sorter(false), "");
        assert_eq!(autoit_int(" 42x"), 42);
        assert_eq!(normalize_guid_key(" 024116 "), "24116");
        assert_eq!(normalize_guid_key("0"), "0");
        assert!(contains_ci("BuildMenuList", "buildmenu"));
        assert!(guids_equal("00123", "123"));
        assert!(!guids_equal("123", "1234"));
    }

    #[test]
    fn tag_parser_counts_lines_like_file_read_to_array() {
        let tag = parse_mod_tag(b"Trigger\r\n");
        assert_eq!(tag.line_count, 1);
        assert_eq!(tag.first_line, "Trigger");
        assert_eq!(tag.content_type, "");
        let tag = parse_mod_tag(b"[ModTool]\r\nProduct\r\n\r\nGUIDs used:\r\n2000000001\r\n");
        assert_eq!(tag.line_count, 5);
        assert_eq!(tag.first_line, "[ModTool]");
        assert_eq!(tag.content_type, "Product");
        let tag = parse_mod_tag(b"Bonus-Mod\nSetting\n");
        assert_eq!(tag.first_line, "Bonus-Mod");
        assert_eq!(tag.content_type, "Setting");
    }
}
