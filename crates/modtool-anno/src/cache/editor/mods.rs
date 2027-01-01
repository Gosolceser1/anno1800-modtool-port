//! Objects of the installed mods.

use super::*;

impl EditorCache {
    /// Port of `addInternalMods()` (lines 586-599): read every `*.xml` in
    /// `EditorFiles/_tAll` and integrate it with `isModTool = false`.
    ///
    /// The C# aborts the whole loop on the first malformed file (the caller
    /// catches it); the port records a warning and continues.
    pub fn add_internal_mods(
        &mut self,
        layout: &CacheLayout,
        log: &mut BuildLog,
    ) -> Result<InternalModsReport, CacheError> {
        self.add_internal_mods_and(layout, log, |_, _| {}, |_, ()| {})
    }

    /// Also does `work` with every file that is read, on all cores, and gives
    /// the results to `keep` in the order of the files. Reading them again
    /// would take as long as the rest.
    pub(in crate::cache) fn add_internal_mods_and<T: Send>(
        &mut self,
        layout: &CacheLayout,
        log: &mut BuildLog,
        work: impl Fn(&Path, Result<&Document, &CacheError>) -> T + Sync,
        mut keep: impl FnMut(&Path, T),
    ) -> Result<InternalModsReport, CacheError> {
        let t_all = layout.t_all_dir();
        let files = list_xml_files(&t_all)?;
        let context = IntegrateContext {
            is_mod_tool: false,
            author: "",
            layout,
        };
        let mut report = InternalModsReport {
            directory: t_all,
            files_seen: files.len(),
            ..InternalModsReport::default()
        };
        // In portions, because all documents together need a lot of memory.
        for files in files.chunks(1000) {
            let read = |file: &PathBuf| {
                let document = read_document(file);
                let result = work(file, document.as_ref());
                (document, result)
            };
            for (file, (document, result)) in files.iter().zip(parallel(files, |_| {}, read)) {
                keep(file, result);
                match document {
                    Ok(document) => {
                        report.files_loaded += 1;
                        let integrated = self.integrate(&document, &context, log);
                        report.integrated.accumulate(&integrated);
                    }
                    Err(error) => {
                        report.files_failed += 1;
                        log.warning(
                            "internal_file_unreadable",
                            format!("addInternalMods: {error}"),
                            Some(file),
                        );
                    }
                }
            }
        }
        Ok(report)
    }

    /// Port of `addExternalMods(folder, info)` (lines 601-666): scan the direct
    /// subdirectories of `folder` as mods (names starting with `.` or `-` are
    /// ignored), integrate their `assets.xml`/`texts_<lang>.xml`, record the
    /// `data` subfolders to copy to `modgraphics`, and collect ModTool mod
    /// files for mods carrying `modtool.tag`.
    ///
    /// The original copies the `data` subfolders immediately; the port records
    /// [`GraphicsCopy`] entries that [`CacheBuild::write`] performs.
    pub fn add_external_mods(
        &mut self,
        folder: &Path,
        info: &str,
        layout: &CacheLayout,
        progress_total: usize,
        log: &mut BuildLog,
    ) -> ExternalModsReport {
        let mut report = ExternalModsReport {
            folder: folder.to_path_buf(),
            ..ExternalModsReport::default()
        };
        let entries = match fs::read_dir(folder) {
            Ok(entries) => entries,
            Err(error) => {
                log.push(
                    DiagnosticLevel::Warning,
                    "mods_folder_missing",
                    format!(
                        "addExternalMods: cannot scan {}{}: {error}",
                        info,
                        folder.display()
                    ),
                    Some(folder),
                );
                return report;
            }
        };
        let mut directories: Vec<(String, PathBuf)> = Vec::new();
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') || name.starts_with('-') {
                continue;
            }
            directories.push((name, path));
        }
        directories.sort_by_cached_key(|(name, _)| modtool_core::files::windows_order_key(name));
        report.mods_scanned = directories.len();

        for (name, mod_dir) in directories {
            log.status(info, &name, report.mods_integrated, progress_total);
            let author = read_mod_author(&mod_dir);
            let assets_rel = ["data", "config", "export", "main", "asset", "assets.xml"];
            let Some(assets_path) = resolve_case_insensitive(&mod_dir, &assets_rel) else {
                log.info(
                    "mod_without_assets",
                    format!("addExternalMods: {info}{name} has no assets.xml; skipped"),
                    Some(&mod_dir),
                );
                continue;
            };
            let assets_document = match read_document(&assets_path) {
                Ok(document) => document,
                Err(error) => {
                    log.info(
                        "mod_assets_unreadable",
                        format!(
                            "addExternalMods: {info}{name} assets.xml unreadable; skipped: {error}"
                        ),
                        Some(&assets_path),
                    );
                    continue;
                }
            };

            let text_name = format!("texts_{}.xml", self.language);
            let text_rel = ["data", "config", "gui", text_name.as_str()];
            let mut has_language = false;
            let mut language_entries = 0usize;
            if let Some(text_path) = resolve_case_insensitive(&mod_dir, &text_rel) {
                match read_document(&text_path) {
                    Ok(text_document) => {
                        let collection =
                            collect_text_entries(&text_document, TextEntryKind::ModOps);
                        language_entries = self.apply_text_entries(&text_path, collection, log);
                        has_language = true;
                    }
                    Err(error) => {
                        log.warning(
                            "mod_texts_unreadable",
                            format!("addExternalMods: {info}{name} language file ignored: {error}"),
                            Some(&text_path),
                        );
                    }
                }
            }

            let is_modtool = resolve_case_insensitive(&mod_dir, &["modtool.tag"]).is_some();
            let modtool_desc = resolve_case_insensitive(&mod_dir, &["modtool.desc"])
                .and_then(|path| read_text_file(&path).ok())
                .map(|text| text.trim().to_owned())
                .filter(|text| !text.is_empty());

            let generated_before = log.generated_mod_files.len();
            let context = IntegrateContext {
                is_mod_tool: is_modtool,
                author: &author,
                layout,
            };
            let integrated = self.integrate(&assets_document, &context, log);
            let generated_files = log.generated_mod_files.len() - generated_before;
            report.integrated.accumulate(&integrated);
            report.mods_integrated += 1;

            // Copy every directory of <mod>/data except "config" to
            // <modgraphics>/data/<name> (CopyAll semantics in write()).
            let mut graphics_dirs: Vec<String> = Vec::new();
            if let Some(data_dir) = resolve_case_insensitive(&mod_dir, &["data"])
                && let Ok(entries) = fs::read_dir(&data_dir)
            {
                let mut names: Vec<(String, PathBuf)> = entries
                    .flatten()
                    .filter_map(|entry| {
                        let path = entry.path();
                        path.is_dir()
                            .then(|| (entry.file_name().to_string_lossy().into_owned(), path))
                    })
                    .filter(|(dir_name, _)| dir_name != "config")
                    .collect();
                names.sort_by_cached_key(|(name, _)| modtool_core::files::windows_order_key(name));
                for (dir_name, source) in names {
                    match SafeRelativePath::parse(&dir_name) {
                        Ok(safe) if safe.components().len() == 1 => {
                            graphics_dirs.push(dir_name.clone());
                            log.graphics_copies.push(GraphicsCopy {
                                mod_name: name.clone(),
                                source,
                                data_subdir: dir_name,
                                info: info.to_owned(),
                            });
                        }
                        _ => log.warning(
                            "unsafe_mod_graphics_dir",
                            format!(
                                "addExternalMods: {info}{name} data folder {dir_name:?} is not a safe directory name; not copied"
                            ),
                            Some(&mod_dir),
                        ),
                    }
                }
            }

            log.mods.push(ModScan {
                name: name.clone(),
                folder: mod_dir,
                info: info.to_owned(),
                author,
                is_modtool,
                has_language,
                assets: integrated.assets_seen,
                language_entries,
                generated_files,
                graphics_dirs,
                modtool_desc,
            });
        }
        report
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_empty_mod(mod_dir: &Path) {
        let assets = mod_dir.join("data/config/export/main/asset/assets.xml");
        fs::create_dir_all(assets.parent().unwrap()).unwrap();
        fs::write(assets, "<ModOps></ModOps>").unwrap();
    }

    #[test]
    fn add_external_mods_scans_mod_folders_in_windows_order() {
        let temp = tempfile::tempdir().unwrap();
        let mods_root = temp.path().join("mods");
        let names = [
            "mod_-m", "mod_1", "mod_a", "mod_B1", "mod_b10", "mod_b9", "mod_k", "mod__u",
        ];
        for name in names {
            write_empty_mod(&mods_root.join(name));
        }
        let mut expected = names;
        expected.sort_by_cached_key(|name| modtool_core::files::windows_order_key(name));
        assert_eq!(expected, names, "test names are in Windows folder order");

        let layout = CacheLayout::from_app_root(temp.path().join("app"));
        let mut cache = EditorCache::new("english");
        let mut log = BuildLog::default();
        let report =
            cache.add_external_mods(&mods_root, "ModTool: ", &layout, names.len(), &mut log);
        assert_eq!(report.mods_scanned, names.len());
        let actual: Vec<String> = log.mods.iter().map(|scan| scan.name.clone()).collect();
        let expected: Vec<String> = names.iter().map(|name| (*name).to_owned()).collect();
        assert_eq!(actual, expected);
    }

    #[test]
    fn add_external_mods_lists_graphics_data_folders_in_windows_order() {
        let temp = tempfile::tempdir().unwrap();
        let mods_root = temp.path().join("mods");
        let mod_dir = mods_root.join("GraphicsMod");
        write_empty_mod(&mod_dir);
        let names = ["-m", "1", "a", "B1", "b10", "b9", "k", "_u"];
        for name in names {
            fs::create_dir_all(mod_dir.join("data").join(name)).unwrap();
        }
        let mut expected = names;
        expected.sort_by_cached_key(|name| modtool_core::files::windows_order_key(name));
        assert_eq!(expected, names, "test names are in Windows folder order");

        let layout = CacheLayout::from_app_root(temp.path().join("app"));
        let mut cache = EditorCache::new("english");
        let mut log = BuildLog::default();
        let report = cache.add_external_mods(&mods_root, "ModTool: ", &layout, 1, &mut log);
        assert_eq!(report.mods_integrated, 1);
        assert_eq!(log.mods.len(), 1);
        let actual = &log.mods[0].graphics_dirs;
        let expected: Vec<String> = names.iter().map(|name| (*name).to_owned()).collect();
        assert_eq!(actual, &expected);
    }
}
