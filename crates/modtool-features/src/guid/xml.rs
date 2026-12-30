//! "Reading numbers from XML files."

use super::*;

pub(super) fn parse_document(path: &Path) -> Result<Document, GuidManagerError> {
    let bytes = fs::read(path).map_err(|source| GuidManagerError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    Document::parse_bytes(&bytes).map_err(|source| GuidManagerError::Xml {
        path: path.to_path_buf(),
        source,
    })
}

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
    mods.sort_by_key(|module| module.0.to_ascii_lowercase());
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
    for name in LANGUAGE_TEXT_FILES {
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
        extra.sort();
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
        let list = ["1010052", "1010117", "114340"].map(str::to_owned);
        let convert = |guid, region| workforce_for_region(guid, region, &list);
        assert_eq!(convert("1010117", "Africa"), ("114340".into(), Some(9)));
        assert_eq!(convert("1010117", "Moderate"), ("1010117".into(), Some(0)));
        assert_eq!(convert("1010117", "Moderate;Africa"), (String::new(), None));
        assert_eq!(convert("1010017", "Africa"), ("1010017".into(), None));
        assert_eq!(convert("1010117", ""), ("1010117".into(), None));
    }

    #[test]
    fn participant_tables_match_source_literals() {
        assert_eq!(PARTICIPANTS.len(), 12);
        assert_eq!(PARTICIPANTS[0].workforce, 1_010_052);
        assert_eq!(PARTICIPANTS[9].workforce, 114_340);
        assert_eq!(PARTICIPANTS[9].resident, 114_329);
        assert_eq!(PARTICIPANTS[11].workforce, 124_478);
        assert_eq!(Region::Moderate.participant_indices(), &[0, 1, 2, 3, 4, 11]);
        assert_eq!(Region::Colony01.default_participant(), 5);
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
}
