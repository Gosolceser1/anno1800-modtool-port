//! "Giving unused numbers free (`RELEASEUNUSEDGUIDS`)."

use std::collections::BTreeSet;

use modtool_mods::LEGACY_SOURCE;

use modtool_core::xml::read_xml_document;

use super::*;

/// Folders scanned by `RELEASEUNUSEDGUIDS` (47948-47996).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReleaseRoots {
    /// `$APPSOURCE & "_tAll"` (`EditorFiles\_tAll`): files matching
    /// `*_MOD].xml`.
    pub modtool_xml_dir: Option<PathBuf>,
    /// `$GGANNOPATH & "\mods"`: one folder per mod.
    pub game_mods_dir: Option<PathBuf>,
    /// `$GGTARGET` (`new_mods`): one folder per mod.
    pub target_mods_dir: Option<PathBuf>,
    /// `SORTER()` prefix for target mod folders (`"_"` when
    /// `$G_MODTOOL_FIRST = 1`).
    pub target_prefix: Option<String>,
    /// Locale file inside the Docklands editor output
    /// (`$APPTEMP\Docklands\data\config\gui\texts_*.xml`).
    pub docklands_texts: Option<PathBuf>,
}

/// Result of [`release_unused_guids`].
#[derive(Debug, Clone)]
pub struct ReleaseReport {
    /// Mod-range GUIDs that were in `previous` and are no longer found.
    pub released: Vec<u32>,
    /// Mod-range GUIDs newly discovered by the rescan.
    pub added: Vec<u32>,
    /// Mod-range GUIDs that stay reserved although no mod uses them.
    pub reserved: Vec<u32>,
    /// Files parsed during the rescan.
    pub scanned_files: usize,
    pub warnings: Vec<String>,
    /// The rebuilt registry (reserved GUIDs and non-mod GUIDs preserved).
    pub registry: GuidRegistry,
}

/// `RELEASEUNUSEDGUIDS($VERBOSE = 1)` (47948-47996): rebuild the used-GUID list
/// from the mod files and return the GUIDs that are no longer used.
///
/// Sources, matching the original order:
/// 1. `EditorFiles\_tAll\*_MOD].xml` (skipping names starting with `.`/`-`),
/// 2. `<game>\mods\<mod>\data\config\export\main\asset\assets.xml`,
/// 3. `<target>\<mod>\data\config\export\main\asset\assets.xml`
///    (`<mod>` may carry the `_` prefix from [`ReleaseRoots::target_prefix`]).
///
/// A mod that is switched off (`-name`) keeps its numbers in 2 and 3. The
/// original skips those folders (47976, 47985) and gives their numbers free;
/// a new object could then get one and clash with the mod once it is switched
/// on again.
///
/// Each file contributes `//Standard/GUID`, `//Standard/InfoDescription`,
/// `//Skin/SkinName` and `//Skin/SkinDescription` values at or above the
/// registry base (`RELEASEUNUSEDGUIDS_XMLGET`). Hard-coded reservations and
/// Docklands text GUIDs are preserved (defect fix).
pub fn release_unused_guids(previous: &GuidRegistry, roots: &ReleaseRoots) -> ReleaseReport {
    let base = previous.base();
    let mut registry = GuidRegistry::with_range(base, previous.max());
    registry.reserve_legacy_builtin_guids();
    // Keep known non-mod GUIDs (full collision information from catalog scans).
    for guid in previous.guids() {
        if guid.value() < base {
            registry.insert(guid, "previous");
        }
    }
    let mut report = ReleaseReport {
        released: Vec::new(),
        added: Vec::new(),
        reserved: Vec::new(),
        scanned_files: 0,
        warnings: Vec::new(),
        registry,
    };

    // 1. EditorFiles\_tAll\*_MOD].xml
    if let Some(dir) = &roots.modtool_xml_dir {
        match fs::read_dir(dir) {
            Ok(entries) => {
                let mut files: Vec<PathBuf> = entries
                    .filter_map(Result::ok)
                    .filter(modtool_core::files::is_file)
                    .map(|entry| entry.path())
                    .collect();
                files.sort_by_cached_key(|path| {
                    modtool_core::files::windows_order_key(
                        &path.file_name().unwrap_or_default().to_string_lossy(),
                    )
                });
                for path in files {
                    let name = path
                        .file_name()
                        .map(|name| name.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    if name.starts_with('.') || name.starts_with('-') {
                        continue;
                    }
                    if !name.to_ascii_lowercase().ends_with("_mod].xml") {
                        continue;
                    }
                    report.scanned_files += 1;
                    match read_xml_document(&path) {
                        Ok(doc) if doc.is_well_formed() => {
                            collect_release_guids(&doc, &mut report.registry, base, &path)
                        }
                        Ok(_) => report.warnings.push(format!(
                            "{}: XML is not well-formed; skipped",
                            path.display()
                        )),
                        Err(error) => report.warnings.push(error.to_string()),
                    }
                }
            }
            Err(error) => report.warnings.push(format!("{}: {error}", dir.display())),
        }
    }

    // 2. <game>\mods\<mod>\...
    if let Some(dir) = &roots.game_mods_dir {
        match list_mod_folders(dir) {
            Ok(mods) => {
                for (_name, _root, assets) in mods {
                    if !assets.is_file() {
                        continue;
                    }
                    report.scanned_files += 1;
                    match read_xml_document(&assets) {
                        Ok(doc) if doc.is_well_formed() => {
                            collect_release_guids(&doc, &mut report.registry, base, &assets)
                        }
                        Ok(_) => report.warnings.push(format!(
                            "{}: XML is not well-formed; skipped",
                            assets.display()
                        )),
                        Err(error) => report.warnings.push(error.to_string()),
                    }
                }
            }
            Err(message) => report.warnings.push(message),
        }
    }

    // 3. <target>\<SORTER()><mod>\...
    if let Some(dir) = &roots.target_mods_dir {
        match fs::read_dir(dir) {
            Ok(entries) => {
                let mut children: Vec<(String, PathBuf)> = entries
                    .filter_map(Result::ok)
                    .filter(modtool_core::files::is_dir)
                    .map(|entry| {
                        (
                            entry.file_name().to_string_lossy().into_owned(),
                            entry.path(),
                        )
                    })
                    .collect();
                children
                    .sort_by_cached_key(|(name, _)| modtool_core::files::windows_order_key(name));
                let prefix = roots.target_prefix.as_deref().unwrap_or("");
                for (name, child) in children {
                    let root = resolve_mod_folder(dir, &name, prefix).unwrap_or(child);
                    let assets = root.join(ASSETS_XML_RELATIVE);
                    if !assets.is_file() {
                        continue;
                    }
                    report.scanned_files += 1;
                    match read_xml_document(&assets) {
                        Ok(doc) if doc.is_well_formed() => {
                            collect_release_guids(&doc, &mut report.registry, base, &assets)
                        }
                        Ok(_) => report.warnings.push(format!(
                            "{}: XML is not well-formed; skipped",
                            assets.display()
                        )),
                        Err(error) => report.warnings.push(error.to_string()),
                    }
                }
            }
            Err(error) => report.warnings.push(format!("{}: {error}", dir.display())),
        }
    }

    // `RELEASEUNUSEDGUIDS` empties the list first (47954): what no mod uses is
    // only reserved.
    let registry = &report.registry;
    let in_mods: BTreeSet<u32> = registry
        .guids()
        .filter(|&guid| registry.witnesses(guid).any(|from| from != LEGACY_SOURCE))
        .map(|guid| guid.value())
        .collect();
    if let Some(path) = &roots.docklands_texts {
        match add_guids_from_texts_file(&mut report.registry, path, base) {
            Ok(_) => {}
            Err(error) => report.warnings.push(error.to_string()),
        }
    }

    let contains = |guid: u32| report.registry.contains(Guid::new(guid));
    report.released = previous
        .guids()
        .map(|guid| guid.value())
        .filter(|value| *value >= base && !contains(*value))
        .collect();
    report.reserved = report
        .registry
        .guids()
        .map(|guid| guid.value())
        .filter(|value| *value >= base && !in_mods.contains(value))
        .collect();
    report.added = report
        .registry
        .guids()
        .map(|guid| guid.value())
        .filter(|value| *value >= base && !previous.contains(Guid::new(*value)))
        .collect();
    report
}

fn collect_release_guids(doc: &Document, registry: &mut GuidRegistry, base: u32, source: &Path) {
    let label = source.display().to_string();
    for value in release_guids(doc) {
        if value >= base {
            registry.insert(Guid::new(value), label.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn release_editor_files_scan_in_windows_order() {
        let dir = tempfile::tempdir().unwrap();
        let t_all = dir.path().join("EditorFiles/_tAll");
        fs::create_dir_all(&t_all).unwrap();
        let names = ["-m", "1", "a", "B1", "b10", "b9", "k", "_u"];
        for name in names {
            let file = format!("1400000001 {name} _MOD].xml");
            fs::write(t_all.join(file), "<Assets><Asset>").unwrap();
        }
        let previous = GuidRegistry::with_legacy_reservations();
        let roots = ReleaseRoots {
            modtool_xml_dir: Some(t_all),
            ..ReleaseRoots::default()
        };
        let report = release_unused_guids(&previous, &roots);
        let actual: Vec<String> = report
            .warnings
            .iter()
            .filter_map(|warning| {
                names
                    .iter()
                    .find(|name| warning.contains(&format!(" {name} _MOD].xml")))
                    .map(|name| (*name).to_owned())
            })
            .collect();
        let expected: Vec<String> = names.iter().map(|name| (*name).to_owned()).collect();
        assert_eq!(actual, expected);
    }

    #[test]
    fn release_target_mod_folders_scan_in_windows_order() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("new_mods");
        let names = ["-m", "1", "a", "B1", "b10", "b9", "k", "_u"];
        for name in names {
            let path = target
                .join(name)
                .join("data/config/export/main/asset/assets.xml");
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, "<ModOps><ModOp>").unwrap();
        }
        let previous = GuidRegistry::with_legacy_reservations();
        let roots = ReleaseRoots {
            target_mods_dir: Some(target.clone()),
            ..ReleaseRoots::default()
        };
        let report = release_unused_guids(&previous, &roots);
        let expected: Vec<String> = names.iter().map(|name| (*name).to_owned()).collect();
        let actual: Vec<String> = report
            .warnings
            .iter()
            .filter_map(|warning| {
                names
                    .iter()
                    .find(|name| warning.contains(&target.join(name).display().to_string()))
                    .map(|name| (*name).to_owned())
            })
            .collect();
        assert_eq!(actual, expected);
    }
}
