//! "Reading numbers from XML files."

use super::*;

/// `//Standard/GUID` and `//Standard/InfoDescription` under any `Standard`
/// element, in document order.
pub(super) fn standard_occurrences(doc: &Document) -> Vec<(u32, GuidField, NodeId)> {
    let mut out = Vec::new();
    let root = doc.root();
    for standard in doc.descendants_named(root, "Standard") {
        for child in doc.child_elements(standard) {
            let Some(name) = doc.name(child) else {
                continue;
            };
            let field = match name {
                "GUID" => GuidField::StandardGuid,
                "InfoDescription" => GuidField::InfoDescription,
                _ => continue,
            };
            let Some(text) = doc.text_content(child) else {
                continue;
            };
            let Some(value) = modtool_core::parse::parse_decimal_u32(text.trim()) else {
                continue;
            };
            if (GUID_MIN..=GUID_MAX).contains(&value) {
                out.push((value, field, child));
            }
        }
    }
    out
}

/// `//Values/Standard/GUID` (`GUIDCHECK`).
pub(super) fn values_standard_guids(doc: &Document) -> Vec<u32> {
    let mut out = Vec::new();
    let root = doc.root();
    for values in doc.descendants_named(root, "Values") {
        for standard in doc.child_elements(values) {
            if doc.name(standard) != Some("Standard") {
                continue;
            }
            for child in doc.child_elements(standard) {
                if doc.name(child) != Some("GUID") {
                    continue;
                }
                if let Some(text) = doc.text_content(child)
                    && let Some(value) = modtool_core::parse::parse_decimal_u32(text.trim())
                {
                    out.push(value);
                }
            }
        }
    }
    out
}

/// `RELEASEUNUSEDGUIDS_XMLGET` (47921-47947): `//Standard/GUID`,
/// `//Standard/InfoDescription`, `//Skin/SkinName`, `//Skin/SkinDescription`.
pub(super) fn release_guids(doc: &Document) -> Vec<u32> {
    let mut out = Vec::new();
    let root = doc.root();
    for parent_name in ["Standard", "Skin"] {
        for parent in doc.descendants_named(root, parent_name) {
            for child in doc.child_elements(parent) {
                let Some(name) = doc.name(child) else {
                    continue;
                };
                let wanted = matches!(
                    (parent_name, name),
                    ("Standard", "GUID")
                        | ("Standard", "InfoDescription")
                        | ("Skin", "SkinName")
                        | ("Skin", "SkinDescription")
                );
                if !wanted {
                    continue;
                }
                if let Some(text) = doc.text_content(child)
                    && let Some(value) = modtool_core::parse::parse_decimal_u32(text.trim())
                {
                    out.push(value);
                }
            }
        }
    }
    out
}

/// Sorted mod folders under `folder`: `(name, root, assets.xml path)`.
pub(super) fn list_mod_folders(folder: &Path) -> Result<Vec<(String, PathBuf, PathBuf)>, String> {
    let entries = fs::read_dir(folder).map_err(|error| format!("{}: {error}", folder.display()))?;
    let mut mods: Vec<(String, PathBuf)> = entries
        .filter_map(Result::ok)
        .filter(modtool_core::files::is_dir)
        .map(|entry| {
            (
                entry.file_name().to_string_lossy().into_owned(),
                entry.path(),
            )
        })
        .collect();
    mods.sort_by_cached_key(|(name, _)| modtool_core::files::windows_order_key(name));
    Ok(mods
        .into_iter()
        .map(|(name, root)| {
            let assets = root.join(ASSETS_XML_RELATIVE);
            (name, root, assets)
        })
        .collect())
}

/// Existing `texts_*.xml` files in `gui_dir` (hard-coded language list plus any
/// other matching file), sorted.
pub(super) fn gui_texts_files(gui_dir: &Path) -> Vec<PathBuf> {
    if !gui_dir.is_dir() {
        return Vec::new();
    }
    let mut found: Vec<PathBuf> = Vec::new();
    for name in crate::translation::GAME_TEXT_FILES {
        let path = gui_dir.join(name);
        if path.is_file() {
            found.push(path);
        }
    }
    if let Ok(entries) = fs::read_dir(gui_dir) {
        let mut extra: Vec<PathBuf> = entries
            .filter_map(Result::ok)
            .filter(modtool_core::files::is_file)
            .map(|entry| entry.path())
            .filter(|path| {
                let name = path
                    .file_name()
                    .map(|name| name.to_string_lossy().to_ascii_lowercase())
                    .unwrap_or_default();
                name.starts_with("texts_") && name.ends_with(".xml")
            })
            .collect();
        extra.sort_by_cached_key(|path| {
            modtool_core::files::windows_order_key(
                &path.file_name().unwrap_or_default().to_string_lossy(),
            )
        });
        for path in extra {
            if !found.iter().any(|existing| existing == &path) {
                found.push(path);
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn workforce_follows_the_region() {
        let convert = workforce_for_region;
        assert_eq!(convert("1010117", "Africa"), ("114340".into(), Some(9)));
        assert_eq!(convert("1010117", "Moderate"), ("1010117".into(), Some(3)));
        assert_eq!(convert("5406", "Moderate"), ("1010052".into(), Some(0)));
        assert_eq!(convert("5406", "Colony01"), ("5406".into(), Some(12)));
        assert_eq!(convert("1010117", "Moderate;Africa"), (String::new(), None));
        assert_eq!(convert("1010017", "Africa"), ("1010017".into(), None));
        assert_eq!(convert("1010117", ""), ("1010117".into(), None));
    }

    #[test]
    fn workforce_of_the_regions() {
        assert_eq!(Region::Arctic.workforce(), &[112_653, 112_654]);
        assert_eq!(Region::Africa.workforce(), &[114_340, 114_341]);
    }

    #[test]
    fn sep_mod_prefixes_follow_issepmod() {
        assert_eq!(is_sep_mod("_yard_ships"), Some("Ship yard"));
        assert_eq!(is_sep_mod("__trade_route"), Some("Trade route"));
        assert_eq!(is_sep_mod("0fert_x"), Some("Fertility"));
        assert_eq!(is_sep_mod("_field_x"), Some("Farm Field"));
        assert_eq!(is_sep_mod("_my_mod"), None);
        assert_eq!(is_sep_mod("yard"), None);
    }

    #[test]
    fn list_mod_folders_uses_windows_order() {
        let dir = tempfile::tempdir().unwrap();
        let names = ["-m", "1", "a", "B1", "b10", "b9", "k", "_u"];
        for name in names {
            std::fs::create_dir_all(dir.path().join(name)).unwrap();
        }
        let actual: Vec<String> = list_mod_folders(dir.path())
            .unwrap()
            .into_iter()
            .map(|(name, _, _)| name)
            .collect();
        let expected: Vec<String> = names.iter().map(|name| (*name).to_owned()).collect();
        assert_eq!(actual, expected);
    }

    #[test]
    fn gui_texts_files_lists_in_windows_order() {
        let dir = tempfile::tempdir().unwrap();
        let names = ["-m", "1", "a", "B1", "b10", "b9", "k", "_u"];
        for name in names {
            std::fs::write(dir.path().join(format!("texts_{name}.xml")), b"<A/>").unwrap();
        }
        let actual: Vec<String> = gui_texts_files(dir.path())
            .into_iter()
            .map(|path| path.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        let expected: Vec<String> = names
            .iter()
            .map(|name| format!("texts_{name}.xml"))
            .collect();
        assert_eq!(actual, expected);
    }
}
