//! Runs all steps and writes the result.

use super::*;

/// Report returned by [`CacheBuild::write`].
#[derive(Debug, Clone, Default, Serialize)]
pub struct WriteReport {
    pub cache_files: Vec<PathBuf>,
    pub collection: Option<PathBuf>,
    pub menus: Option<PathBuf>,
    pub mod_files: Vec<PathBuf>,
    pub graphics_targets: Vec<PathBuf>,
    pub copied_files: usize,
    pub skipped_existing_files: usize,
    pub diagnostics: Vec<CacheDiagnostic>,
}

/// Complete result of a cache build. Pure: no files are written until
/// [`CacheBuild::write`] is called.
#[derive(Debug, Clone, Serialize)]
pub struct CacheBuild {
    pub mode: CacheMode,
    pub layout: CacheLayout,
    pub language: String,
    pub options: CacheOptions,
    pub cache: EditorCache,
    /// `None` only if collection creation failed; otherwise the merged
    /// `collection.xml` and build-menu XML.
    pub collection: Option<CollectionFiles>,
    /// Counters from `cleanLanguage`; `None` for `-c`.
    pub clean: Option<CleanReport>,
    pub log: BuildLog,
}

impl CacheBuild {
    /// Structured diagnostics collected during the build.
    pub fn diagnostics(&self) -> &[CacheDiagnostic] {
        &self.log.diagnostics
    }

    /// Write everything that belongs to the mode; a collection-only build has
    /// no cache files.
    pub fn write(&self) -> Result<WriteReport, CacheError> {
        let mut report = WriteReport::default();

        // ModTool-authored mod files (`integrate` saves into _tAll and *MODs).
        for generated in &self.log.generated_mod_files {
            let Some(safe) = Self::safe_single_component(&generated.filename) else {
                report.diagnostics.push(CacheDiagnostic {
                    level: DiagnosticLevel::Warning,
                    code: "unsafe_mod_filename",
                    message: format!(
                        "write: generated file name {:?} is not safe; skipped",
                        generated.filename
                    ),
                    path: None,
                });
                continue;
            };
            let t_all = self.layout.editor_files_dir.join("_tAll");
            let target = t_all.join(safe.as_path());
            write_bytes_file(&target, generated.xml.as_bytes())?;
            report.mod_files.push(target);
            if let Some(folder) = &generated.mod_folder {
                let Some(folder_safe) = Self::safe_single_component(folder) else {
                    report.diagnostics.push(CacheDiagnostic {
                        level: DiagnosticLevel::Warning,
                        code: "unsafe_mod_folder",
                        message: format!(
                            "write: mod folder {folder:?} is not safe; file only written to _tAll"
                        ),
                        path: None,
                    });
                    continue;
                };
                let target = self
                    .layout
                    .editor_files_dir
                    .join(folder_safe.as_path())
                    .join(safe.as_path());
                write_bytes_file(&target, generated.xml.as_bytes())?;
                report.mod_files.push(target);
            }
        }

        // Mod data folders copied to modgraphics/data/<name> (CopyAll rules).
        let CacheOptions {
            force_model_copy: force,
            before_copy,
        } = self.options;
        for copy in &self.log.graphics_copies {
            let Some(safe) = Self::safe_single_component(&copy.data_subdir) else {
                report.diagnostics.push(CacheDiagnostic {
                    level: DiagnosticLevel::Warning,
                    code: "unsafe_mod_graphics_dir",
                    message: format!(
                        "write: data folder {:?} of mod {} is not safe; skipped",
                        copy.data_subdir, copy.mod_name
                    ),
                    path: Some(copy.source.clone()),
                });
                continue;
            };
            let target = self
                .layout
                .modgraphics_dir
                .join("data")
                .join(safe.as_path());
            let copy_report = copy_tree(
                &copy.source,
                &target,
                force,
                before_copy.unwrap_or(|_| {}),
                &mut report.diagnostics,
            );
            report.copied_files += copy_report.files_copied;
            report.skipped_existing_files += copy_report.files_skipped_existing;
            report.graphics_targets.push(target);
        }

        // collection.xml and the global build menu.
        if let Some(collection) = &self.collection {
            let path = &self.layout.collection_path;
            write_bytes_file(path, collection.collection_xml.as_bytes())?;
            report.collection = Some(path.clone());
            let path = self.layout.build_menu_path();
            write_bytes_file(&path, collection.menus_xml.as_bytes())?;
            report.menus = Some(path);
        }

        // The eleven cache files (saveCache).
        if !matches!(self.mode, CacheMode::CollectionOnly) {
            report.cache_files = self.cache.write_cache_files(&self.layout.cache_out_dir)?;
        }
        Ok(report)
    }

    fn safe_single_component(value: &str) -> Option<SafeRelativePath> {
        SafeRelativePath::parse(value)
            .ok()
            .filter(|path| path.components().len() == 1)
    }
}

/// Builder that orchestrates the ported functions for a full build or
/// `-c`.
#[derive(Debug, Clone)]
pub struct CacheBuilder {
    layout: CacheLayout,
    language: String,
    options: CacheOptions,
    mode: CacheMode,
}

impl CacheBuilder {
    pub fn new(layout: CacheLayout) -> Self {
        Self {
            layout,
            language: "english".to_owned(),
            options: CacheOptions::default(),
            mode: CacheMode::Full,
        }
    }

    /// Convenience constructor using the standard layout below `app_root`.
    pub fn from_app_root(app_root: impl Into<PathBuf>) -> Self {
        Self::new(CacheLayout::from_app_root(app_root))
    }

    /// Set the language argument (`g_lang`).
    ///
    /// This is the normalised lower-case game language (`english`, `german`,
    /// …) used verbatim for the `texts_<lang>.xml` inputs. The output text
    /// cache file name is canonicalised separately by
    /// [`editor_cache_file_names`] to the original `$G_LANG_NAMES` casing
    /// (`texts_English.cache`, `texts_German.cache`, …).
    pub fn language(mut self, language: impl Into<String>) -> Self {
        self.language = language.into();
        self
    }

    pub fn options(mut self, options: CacheOptions) -> Self {
        self.options = options;
        self
    }

    pub fn mode(mut self, mode: CacheMode) -> Self {
        self.mode = mode;
        self
    }

    pub fn layout(&self) -> &CacheLayout {
        &self.layout
    }

    pub fn build(&self) -> Result<CacheBuild, CacheError> {
        match &self.mode {
            CacheMode::Full => self.build_full(),
            CacheMode::CollectionOnly => self.build_collection_only(),
        }
    }

    /// Full build: `CreateCache.exe <lang> <Anno-Path> [-f]`.
    ///
    /// Mirrors `Main` (decompiled lines 239-325), including the call order
    /// `integrateAnnoLang` -> `addInternalMods` -> `addExternalMods(Temp)` ->
    /// `addExternalMods(new_mods)` -> `addExternalMods(<Anno>\mods)` ->
    /// `CreateCollection` -> `cleanLanguage` -> `saveCache` -> status OK.
    fn build_full(&self) -> Result<CacheBuild, CacheError> {
        let language = validate_language(&self.language)?;
        let mut cache = EditorCache::new(&language);
        let mut log = BuildLog::default();
        cache.init_templates(&self.layout.res_dir)?;

        // create language
        let texts_path = self
            .layout
            .source_xml_dir
            .join(format!("texts_{language}.xml"));
        cache.integrate_anno_lang(&texts_path, &mut log)?;

        // mods in NEW_MODS / internal assets
        let mut parts = Vec::new();
        cache.add_internal_mods_and(
            &self.layout,
            &mut log,
            |_, document| {
                document
                    .map(collection_part)
                    .map_err(|error| error.to_string())
            },
            |file, part| parts.push((file_name(file), part)),
        )?;

        let task_total = count_subdirectories(Some(&self.layout.new_mods_dir))
            + count_subdirectories(
                self.layout
                    .anno_dir
                    .as_ref()
                    .map(|anno| anno.join("mods"))
                    .as_ref(),
            );

        let _ = cache.add_external_mods(
            &self.layout.temp_dir,
            "ModTool: ",
            &self.layout,
            task_total,
            &mut log,
        );
        let _ = cache.add_external_mods(
            &self.layout.new_mods_dir,
            "ModTool: ",
            &self.layout,
            task_total,
            &mut log,
        );
        match &self.layout.anno_dir {
            Some(anno) => {
                let _ = cache.add_external_mods(
                    &anno.join("mods"),
                    "Anno 1800: ",
                    &self.layout,
                    task_total,
                    &mut log,
                );
            }
            None => log.info(
                "anno_dir_unset",
                "game mods folder not configured; Anno 1800 mods skipped",
                None,
            ),
        }

        // original assets
        log.status("", "Creating collection...", 0, 100);
        let generated = log.generated_mod_files.clone();
        let collection = add_generated(parts, &generated, &mut log);

        // creating collection -> cleanLanguage -> saveCache
        let collection_document = Document::parse(&collection.collection_xml)?;
        let include_texts = load_include_texts(&self.layout, &mut log);
        let clean_report = cache.clean_language(&collection_document, &include_texts, &mut log);
        cache.prepare_save_lines();
        log.status("", "OK", 100, 100);
        Ok(CacheBuild {
            mode: CacheMode::Full,
            layout: self.layout.clone(),
            language,
            options: self.options.clone(),
            cache,
            collection: Some(collection),
            clean: Some(clean_report),
            log,
        })
    }

    /// `CreateCache.exe -c` / `-io`: recreate `collection.xml` and the build
    /// menu only. The C# exits before `initTemplates()` and `saveCache()`.
    fn build_collection_only(&self) -> Result<CacheBuild, CacheError> {
        let mut log = BuildLog::default();
        let mut cache = EditorCache::new(&self.language);
        let collection = create_collection(&self.layout.editor_files_dir, &[], false, &mut log)?;
        cache.templates = TemplateGroups::default();
        Ok(CacheBuild {
            mode: CacheMode::CollectionOnly,
            layout: self.layout.clone(),
            language: self.language.clone(),
            options: self.options.clone(),
            cache,
            collection: Some(collection),
            clean: None,
            log,
        })
    }
}
