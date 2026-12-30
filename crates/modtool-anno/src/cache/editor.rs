//! The lists `CreateCache.exe` collects for the editors.

use super::*;

/// Structured editor cache: the ported static fields of `CreateCache` plus the
/// input resources it loaded.
#[derive(Debug, Clone, Default, Serialize)]
pub struct EditorCache {
    pub language: String,
    pub templates: TemplateGroups,
    pub unsupported: Vec<String>,
    /// `globalLang`: GUID -> text (game texts overridden by mod texts).
    #[serde(skip_serializing_if = "HashMap::is_empty")]
    pub global_lang: HashMap<String, String>,
    /// `inCacheDict`: building GUID -> `;`-joined input product GUIDs.
    pub in_cache_dict: OrderedPairs,
    /// `outCacheDict`: output product GUID -> `;`-joined producer building GUIDs.
    pub out_cache_dict: OrderedPairs,
    /// `modelsCache`: asset GUID -> localized asset name when available.
    pub models_cache: Vec<String>,
    /// `modelsCFGCache`: asset GUID -> `Object/Variations/Item/Filename` value.
    pub models_cfg_cache: Vec<String>,
    /// `skinsCache`: written to `skins.cache` but never populated by the C#.
    pub skins_cache: Vec<String>,
    /// `inCache`: `inputs.cache` lines (mapping + human-readable lines).
    pub in_cache: Vec<String>,
    /// `outCache`: `outputs.cache` lines.
    pub out_cache: Vec<String>,
    pub regions_cache: Vec<String>,
    /// `textOriginalCache`: game texts filtered by `cleanLanguage`.
    pub text_original_cache: Vec<String>,
    /// `textCache`: `texts_<Lang>.cache` lines (file name uses the
    /// `$G_LANG_NAMES` spelling, e.g. `texts_German.cache`, via
    /// [`editor_cache_file_names`]).
    pub text_cache: Vec<String>,
    pub icon_cache: Vec<String>,
    pub guids_cache: Vec<String>,
    /// `rarity`: `guid->Rarity` lines built by `cleanLanguage`.
    pub rarity: Vec<String>,
    /// Internal key -> line index for `text_cache`, maintained by the cache
    /// methods. Rebuild with [`EditorCache::rebuild_indexes`] if the public
    /// lists are edited directly.
    #[serde(skip)]
    #[doc(hidden)]
    pub text_cache_index: HashMap<String, usize>,
    /// Internal key -> line index for `icon_cache`.
    #[serde(skip)]
    #[doc(hidden)]
    pub icon_cache_index: HashMap<String, usize>,
    /// Internal key -> line index for `regions_cache`.
    #[serde(skip)]
    #[doc(hidden)]
    pub regions_cache_index: HashMap<String, usize>,
    /// Internal key -> line index for `rarity`.
    #[serde(skip)]
    #[doc(hidden)]
    pub rarity_index: HashMap<String, usize>,
}

/// Report returned by [`EditorCache::init_templates`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct TemplateLoadReport {
    pub unsupported: usize,
    pub product: usize,
    pub farm: usize,
    pub factory: usize,
    pub item: usize,
    pub vehicle: usize,
    pub public: usize,
    pub skin: usize,
}

/// Context for [`EditorCache::integrate`].
#[derive(Debug, Clone, Copy)]
pub struct IntegrateContext<'a> {
    /// Port of the `isModTool` parameter: emit ModTool-authored ModOp files.
    pub is_mod_tool: bool,
    /// Port of `this_author` (from `modinfo.Json` / previous value).
    pub author: &'a str,
    /// `modgraphics` and `res` give the absolute icon paths in `icons.cache`.
    pub layout: &'a CacheLayout,
}

/// Counters returned by [`EditorCache::integrate`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct IntegrateReport {
    pub assets_seen: usize,
    pub assets_integrated: usize,
    pub assets_without_guid: usize,
    pub assets_without_template: usize,
    pub icon_entries: usize,
    pub text_entries: usize,
    pub region_entries: usize,
    pub input_updates: usize,
    pub output_updates: usize,
    pub generated_files: usize,
    pub skipped_unsafe_filenames: usize,
}

impl IntegrateReport {
    fn accumulate(&mut self, other: &IntegrateReport) {
        self.assets_seen += other.assets_seen;
        self.assets_integrated += other.assets_integrated;
        self.assets_without_guid += other.assets_without_guid;
        self.assets_without_template += other.assets_without_template;
        self.icon_entries += other.icon_entries;
        self.text_entries += other.text_entries;
        self.region_entries += other.region_entries;
        self.input_updates += other.input_updates;
        self.output_updates += other.output_updates;
        self.generated_files += other.generated_files;
        self.skipped_unsafe_filenames += other.skipped_unsafe_filenames;
    }
}

/// Report returned by [`EditorCache::add_internal_mods`].
#[derive(Debug, Clone, Default, Serialize)]
pub struct InternalModsReport {
    pub directory: PathBuf,
    pub files_seen: usize,
    pub files_loaded: usize,
    pub files_failed: usize,
    pub integrated: IntegrateReport,
}

/// Report returned by [`EditorCache::add_external_mods`].
#[derive(Debug, Clone, Default, Serialize)]
pub struct ExternalModsReport {
    pub folder: PathBuf,
    pub mods_scanned: usize,
    pub mods_integrated: usize,
    pub integrated: IntegrateReport,
}

/// Report returned by [`EditorCache::clean_language`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct CleanReport {
    pub rarity_entries: usize,
    pub model_entries: usize,
    pub models_cfg_entries: usize,
    /// Number of entries of the C# `List<string>` whitelist (duplicates kept).
    pub whitelist_entries: usize,
    /// Number of distinct whitelist values (Rust extension for diagnostics).
    pub whitelist_unique: usize,
    pub kept_texts: usize,
    pub dropped_texts: usize,
}

impl EditorCache {
    /// Create an empty cache for `language` (`g_lang`).
    pub fn new(language: impl Into<String>) -> Self {
        Self {
            language: language.into(),
            ..Self::default()
        }
    }

    /// Port of `translate(guid)` (lines 107-114): globalLang lookup, `""` when
    /// unknown.
    pub fn translate(&self, guid: &str) -> &str {
        self.global_lang.get(guid).map(String::as_str).unwrap_or("")
    }

    /// Rebuild the internal key -> line indexes after direct edits of the
    /// public cache lists.
    pub fn rebuild_indexes(&mut self) {
        self.text_cache_index = build_line_index(&self.text_cache);
        self.icon_cache_index = build_line_index(&self.icon_cache);
        self.regions_cache_index = build_line_index(&self.regions_cache);
        self.rarity_index = build_line_index(&self.rarity);
    }

    /// Insert or replace a `key->value` line in `text_cache` (mod texts use
    /// last-write-wins so a later mod overrides an earlier one).
    fn upsert_text(&mut self, key: &str, value: &str) {
        upsert_line(
            &mut self.text_cache,
            &mut self.text_cache_index,
            key,
            format!("{key}->{value}"),
        );
    }

    /// Add a `key->value` text line only when the key is still unknown (skin
    /// names/descriptions and game texts never override mod texts or each
    /// other).
    fn push_text_fallback(&mut self, key: &str, value: &str) {
        if !self.text_cache_index.contains_key(key) {
            self.text_cache_index
                .insert(key.to_owned(), self.text_cache.len());
            self.text_cache.push(format!("{key}->{value}"));
        }
    }

    fn upsert_icon(&mut self, key: &str, icon_path: &str) {
        upsert_line(
            &mut self.icon_cache,
            &mut self.icon_cache_index,
            key,
            format!("{key}->{icon_path}"),
        );
    }

    fn upsert_region(&mut self, guid: &str, regions: &str) {
        upsert_line(
            &mut self.regions_cache,
            &mut self.regions_cache_index,
            guid,
            format!("{guid}->{regions}"),
        );
    }

    fn upsert_rarity(&mut self, guid: &str, rarity: &str) {
        upsert_line(
            &mut self.rarity,
            &mut self.rarity_index,
            guid,
            format!("{guid}->{rarity}"),
        );
    }

    fn is_unsupported(&self, guid: &str) -> bool {
        self.unsupported.iter().any(|entry| entry == guid)
    }

    /// Port of `initTemplates()` (lines 180-213): load `unsupported.guid` and
    /// `templateGroups.xml` from `res_dir`.
    pub fn init_templates(&mut self, res_dir: &Path) -> Result<TemplateLoadReport, CacheError> {
        let unsupported_path = res_dir.join("unsupported.guid");
        let unsupported_text = read_text_file(&unsupported_path)?;
        self.unsupported = split_text_lines(&unsupported_text)
            .into_iter()
            .map(|line| line.trim().to_owned())
            .filter(|line| !line.is_empty())
            .collect();

        let groups_path = res_dir.join("templateGroups.xml");
        self.templates = TemplateGroups::load(&groups_path)?;
        Ok(TemplateLoadReport {
            unsupported: self.unsupported.len(),
            product: self.templates.product.len(),
            farm: self.templates.farm.len(),
            factory: self.templates.factory.len(),
            item: self.templates.item.len(),
            vehicle: self.templates.vehicle.len(),
            public: self.templates.public.len(),
            skin: self.templates.skin.len(),
        })
    }

    /// Port of `integrateAnnoLang()` (lines 215-237): read
    /// `texts_<lang>.xml`, store every `//Texts/Text` entry in
    /// `textOriginalCache` and in `globalLang`. `<br/>` and `<br>` are removed
    /// from the text value.
    ///
    /// Defect fix: the C# appended duplicate GUIDs as separate lines while
    /// `globalLang` kept the last value. The port keeps one line per GUID
    /// (last value wins, first position preserved) and returns the number of
    /// unique entries stored by this call.
    pub fn integrate_anno_lang(
        &mut self,
        texts_path: &Path,
        log: &mut BuildLog,
    ) -> Result<usize, CacheError> {
        let document = read_document(texts_path)?;
        let collection = collect_text_entries(&document, TextEntryKind::Game);
        let total = collection.total;
        let mut local_index: HashMap<String, usize> = build_line_index(&self.text_original_cache);
        let mut unique: HashSet<String> = HashSet::new();
        for (index, (guid, text)) in collection.entries.into_iter().enumerate() {
            if index % 100 == 0 {
                log.status("", "Reading text objects...", index, total);
            }
            let guid = guid.trim().to_owned();
            if guid.is_empty() {
                continue;
            }
            upsert_line(
                &mut self.text_original_cache,
                &mut local_index,
                &guid,
                format!("{guid}->{text}"),
            );
            self.global_lang.insert(guid.clone(), text);
            unique.insert(guid);
        }
        if let Some(failure) = collection.failure {
            return Err(CacheError::Config(format!(
                "integrateAnnoLang: {} entry {} is missing a <GUID> or <Text> child",
                texts_path.display(),
                failure
            )));
        }
        log.status("", "Reading text objects...", total, total);
        Ok(unique.len())
    }

    /// Port of `integrateLanguage(lang)` (lines 705-724): read a mod's
    /// `texts_<lang>.xml` (`//ModOp/Text`), add entries to `textCache` and
    /// update `globalLang`. The C# catches failures and stops at the broken
    /// entry; this port records a warning and keeps the entries read so far.
    ///
    /// Defect fix: duplicate text GUIDs now replace the earlier line in place
    /// (last-write-wins, matching `globalLang`) instead of accumulating
    /// duplicate keys. Game texts added later by `cleanLanguage` never
    /// override mod/skin entries.
    pub fn integrate_language(&mut self, texts_path: &Path, log: &mut BuildLog) -> usize {
        let document = match read_document(texts_path) {
            Ok(document) => document,
            Err(error) => {
                log.warning(
                    "mod_texts_unreadable",
                    format!("integrateLanguage: {error}"),
                    Some(texts_path),
                );
                return 0;
            }
        };
        let collection = collect_text_entries(&document, TextEntryKind::ModOps);
        self.apply_text_entries(texts_path, collection, log)
    }

    fn apply_text_entries(
        &mut self,
        texts_path: &Path,
        collection: TextEntryCollection,
        log: &mut BuildLog,
    ) -> usize {
        let mut count = 0usize;
        for (guid, text) in collection.entries {
            let guid = guid.trim().to_owned();
            if guid.is_empty() {
                continue;
            }
            self.upsert_text(&guid, &text);
            self.global_lang.insert(guid, text);
            count += 1;
        }
        if let Some(failure) = collection.failure {
            log.warning(
                "mod_texts_incomplete",
                format!(
                    "integrateLanguage: {} entry {} is missing a <GUID> or <Text> child",
                    texts_path.display(),
                    failure
                ),
                Some(texts_path),
            );
        }
        count
    }

    /// Port of `integrate(doc, isModTool)` (lines 769-1045).
    ///
    /// Reads cache fields from every `/ModOps/ModOp/Asset` in document order.
    /// With `isModTool` the asset's ModOp is re-saved to the output list with a
    /// `ModTool/ModToolAuthor` element (and a comment `Author:`/`Autor:`
    /// override) for the `_tAll` and `*MODs` folders; the caller decides
    /// whether those files are written by calling [`CacheBuild::write`].
    ///
    /// Defect fixes over the C# are documented on the module: trimmed/validated
    /// identifiers, GUIDs cached only for integrated assets, empty field
    /// values skipped, exact-token production links with all inputs/outputs,
    /// unsupported building *and* product filtering, stale-entry replacement
    /// on re-integration, and generated ModOps that keep the source child
    /// order.
    pub fn integrate(
        &mut self,
        document: &Document,
        context: &IntegrateContext<'_>,
        log: &mut BuildLog,
    ) -> IntegrateReport {
        let mut report = IntegrateReport::default();
        let Some(root) = document.root_element() else {
            return report;
        };
        if document.name(root) != Some("ModOps") {
            // The C# SelectNodes("/ModOps/ModOp/Asset") simply yields nothing.
            log.warning(
                "integrate_unexpected_root",
                format!(
                    "integrate: expected <ModOps> root, found <{}>",
                    document.name(root).unwrap_or("?")
                ),
                None,
            );
            return report;
        }
        let assets: Vec<NodeId> = document
            .children_named(root, "ModOp")
            .flat_map(|modop| document.children_named(modop, "Asset"))
            .collect();
        let res = absolute_windows_path(&context.layout.res_dir);
        let noicon = format!("{res}\\noicon.png");
        let icon_list = format!("{res}\\icon_list.png");
        let icon_pool = format!("{res}\\icon_pool.png");
        let modgraphics = absolute_windows_path(&context.layout.modgraphics_dir);

        for asset in assets {
            report.assets_seen += 1;
            // xmlNode2.SelectSingleNode("Values/Standard/GUID")
            let Some(guid_node) = document.find_path(asset, &["Values", "Standard", "GUID"]) else {
                report.assets_without_guid += 1;
                log.warning(
                    "asset_without_guid",
                    "integrate: asset without Values/Standard/GUID skipped",
                    None,
                );
                continue;
            };
            let guid = text_trimmed(document, guid_node);
            if guid.is_empty() {
                report.assets_without_guid += 1;
                log.warning(
                    "asset_without_guid",
                    "integrate: asset with an empty Values/Standard/GUID skipped",
                    None,
                );
                continue;
            }
            // xmlNode2 = item (the asset node); then SelectSingleNode("Template").
            let Some(template_node) = document.child(asset, "Template") else {
                report.assets_without_template += 1;
                continue;
            };
            let template = text_trimmed(document, template_node);
            if template.is_empty() {
                report.assets_without_template += 1;
                continue;
            }
            // Defect fix: the C# added the GUID before checking the Template,
            // so template-less, non-integrated assets polluted guids.cache.
            if !self.guids_cache.contains(&guid) {
                self.guids_cache.push(guid.clone());
            }
            report.assets_integrated += 1;

            // Icon cache: noicon.png, icon_list.png or icon_pool.png, unless
            // Values/Standard/IconFilename exists (then modgraphics/<path>).
            let icon_path = if template == "ItemEffectTargetPool" {
                icon_list.clone()
            } else if template == "AssetPool" {
                icon_pool.clone()
            } else if let Some(icon_node) =
                document.find_path(asset, &["Values", "Standard", "IconFilename"])
            {
                let icon_name = text_trimmed(document, icon_node);
                if icon_name.is_empty() {
                    // An empty IconFilename used to produce the bare
                    // modgraphics directory path.
                    noicon.clone()
                } else {
                    format!("{modgraphics}\\{}", icon_name.replace('/', "\\"))
                }
            } else {
                noicon.clone()
            };
            self.upsert_icon(&guid, &icon_path);
            report.icon_entries += 1;
            if let Some(chain_node) =
                document.find_path(asset, &["ModTool", "ModToolProductionChain"])
            {
                let chain = text_trimmed(document, chain_node);
                if !chain.is_empty() {
                    self.upsert_icon(&chain, &icon_path);
                    report.icon_entries += 1;
                }
            }

            // Skin texts: fallback entries; mod texts (added earlier) win and
            // empty names/descriptions are skipped.
            if let Some(skin_name) = document.find_path(asset, &["Values", "Skin", "SkinName"]) {
                let key = text_trimmed(document, skin_name);
                if !key.is_empty() {
                    let translated = self.translate(&key).to_owned();
                    self.push_text_fallback(&guid, &translated);
                    report.text_entries += 1;
                }
            }
            if let Some(skin_desc) =
                document.find_path(asset, &["Values", "Skin", "SkinDescription"])
            {
                let key = text_trimmed(document, skin_desc);
                if !key.is_empty() {
                    let translated = self.translate(&key).to_owned();
                    self.push_text_fallback(&key, &translated);
                    report.text_entries += 1;
                }
            }

            // Region caches: clear stale entries for a re-integrated GUID, skip
            // empty values, and let the last non-empty source win (Building,
            // then Product).
            remove_line_key(
                &mut self.regions_cache,
                &mut self.regions_cache_index,
                &guid,
            );
            if let Some(regions) =
                document.find_path(asset, &["Values", "Building", "AssociatedRegions"])
            {
                let value = text_trimmed(document, regions);
                if !value.is_empty() {
                    self.upsert_region(&guid, &value);
                    report.region_entries += 1;
                }
            }
            if let Some(region) =
                document.find_path(asset, &["Values", "Product", "AssociatedRegion"])
            {
                let value = text_trimmed(document, region);
                if !value.is_empty() {
                    self.upsert_region(&guid, &value);
                    report.region_entries += 1;
                }
            }

            // Production links. Defect fixes over the C#:
            // * every FactoryInputs/Item and FactoryOutputs/Item is used (the
            //   C# read at most two inputs and only the first output);
            // * unsupported building *and* product GUIDs are filtered
            //   consistently (AutoIt re-checks both at load time);
            // * re-integrating a GUID replaces its old links instead of
            //   accumulating stale producers/inputs.
            let building_unsupported = self.is_unsupported(&guid);
            self.out_cache_dict.remove_value_token(&guid);
            self.in_cache_dict.remove(&guid);
            if !building_unsupported {
                for product in
                    collect_product_refs(document, asset, "FactoryOutputs", &self.unsupported)
                {
                    self.out_cache_dict.add_piece(&product, &guid);
                    report.output_updates += 1;
                }
                let inputs =
                    collect_product_refs(document, asset, "FactoryInputs", &self.unsupported);
                if !inputs.is_empty() {
                    report.input_updates += inputs.len();
                    self.in_cache_dict.insert(guid.clone(), inputs.join(";"));
                }
            }

            if context.is_mod_tool {
                self.emit_modtool_file(document, asset, context, log, &mut report);
            }
        }
        report
    }

    /// The `if (isModTool)` branch of `integrate` (lines 891-1030): build the
    /// ModTool-authored ModOp file, choose its `*MODs` folder and record it in
    /// the build log.
    fn emit_modtool_file(
        &self,
        document: &Document,
        asset: NodeId,
        context: &IntegrateContext<'_>,
        log: &mut BuildLog,
        report: &mut IntegrateReport,
    ) {
        let Some(guid_node) = document.find_path(asset, &["Values", "Standard", "GUID"]) else {
            return;
        };
        let guid = text_trimmed(document, guid_node);
        let guid = guid.as_str();
        if guid.is_empty() {
            return;
        }
        let Some(template_node) = document.child(asset, "Template") else {
            return;
        };
        let template = text_trimmed(document, template_node);
        let template = template.as_str();
        if template.is_empty() {
            return;
        }
        let Some(modop) = document.parent(asset) else {
            log.warning(
                "mod_asset_without_modop",
                format!("integrate: asset {guid} has no ModOp parent; not emitted"),
                None,
            );
            return;
        };
        // The parent ModOp is deep-copied into a new <ModOps> document in its
        // original child order (the C# removed and re-appended the asset, which
        // moved it after any siblings/comments) and the author is added.
        let mut out = match Document::parse("<ModOps></ModOps>") {
            Ok(document) => document,
            Err(error) => {
                log.warning(
                    "mod_output_document",
                    format!("integrate: cannot create ModOps document: {error}"),
                    None,
                );
                return;
            }
        };
        let Some(out_root) = out.root_element() else {
            return;
        };
        let new_modop = match out.new_element("ModOp") {
            Ok(node) => node,
            Err(error) => {
                log.warning(
                    "mod_output_document",
                    format!("integrate: cannot create ModOp element: {error}"),
                    None,
                );
                return;
            }
        };
        if let Err(error) = out.append_child(out_root, new_modop) {
            log.warning(
                "mod_output_document",
                format!("integrate: cannot append ModOp element: {error}"),
                None,
            );
            return;
        }
        for attribute in document.attrs(modop) {
            let _ = out.set_attr(new_modop, attribute.name(), &attribute.value());
        }
        for child in document.children(modop) {
            if let Err(error) = copy_subtree(document, child, &mut out, new_modop) {
                log.warning(
                    "mod_output_copy",
                    format!("integrate: cannot copy ModOp child: {error}"),
                    None,
                );
            }
        }

        // Author: default this_author, overridden by the first
        // <!-- Author: ... --> / <!-- Autor: ... --> comment in the document.
        let mut author = context.author.to_owned();
        let comments: Vec<NodeId> = out
            .descendants(out.root())
            .filter(|&node| out.node_kind(node) == Some(NodeKind::Comment))
            .collect();
        for comment_node in comments {
            let Some(value) = out.comment(comment_node) else {
                continue;
            };
            let trimmed = value.trim();
            if trimmed.starts_with("Author:") || trimmed.starts_with("Autor:") {
                // Fix: everything after the first colon belongs to the author
                // (the C# split on ':' and kept only the second field).
                author = value
                    .split_once(':')
                    .map(|(_, rest)| rest.trim().to_owned())
                    .unwrap_or_default();
                break;
            }
        }

        // Add or complete //ModTool/ModToolAuthor.
        let modtool = first_element_named(&out, "ModTool");
        let add_author = |doc: &mut Document, parent: NodeId, text: &str| -> Result<(), XmlError> {
            let child = doc.new_element("ModToolAuthor")?;
            if !text.is_empty() {
                doc.set_text_content(child, text)?;
            }
            doc.append_child(parent, child)?;
            Ok(())
        };
        match modtool {
            None => {
                if let Some(asset_node) = first_element_named(&out, "Asset") {
                    match out.new_element("ModTool") {
                        Ok(modtool_node) => {
                            if let Err(error) = out.append_child(asset_node, modtool_node) {
                                log.warning(
                                    "mod_output_author",
                                    format!("integrate: cannot append ModTool: {error}"),
                                    None,
                                );
                            } else if let Err(error) = add_author(&mut out, modtool_node, &author) {
                                log.warning(
                                    "mod_output_author",
                                    format!("integrate: cannot append ModToolAuthor: {error}"),
                                    None,
                                );
                            }
                        }
                        Err(error) => log.warning(
                            "mod_output_author",
                            format!("integrate: cannot create ModTool: {error}"),
                            None,
                        ),
                    }
                }
            }
            Some(modtool_node) => {
                let existing =
                    all_elements_named(&out, "ModToolAuthor")
                        .into_iter()
                        .find(|&node| {
                            out.parent(node).map(|parent| out.name(parent)) == Some(Some("ModTool"))
                        });
                match existing {
                    Some(node) => {
                        if out.text_content(node).as_deref() == Some("unknown")
                            && let Err(error) = out.set_text_content(node, &author)
                        {
                            log.warning(
                                "mod_output_author",
                                format!("integrate: cannot replace ModToolAuthor: {error}"),
                                None,
                            );
                        }
                    }
                    None => {
                        if let Err(error) = add_author(&mut out, modtool_node, &author) {
                            log.warning(
                                "mod_output_author",
                                format!("integrate: cannot append ModToolAuthor: {error}"),
                                None,
                            );
                        }
                    }
                }
            }
        }

        // File name: "<guid> [<translated guid or guid>_MOD].xml" with invalid
        // file name characters removed.
        let display = self
            .global_lang
            .get(guid)
            .cloned()
            .unwrap_or_else(|| guid.to_owned());
        let raw_name = format!("{guid} [{display}_MOD].xml");
        let filename = remove_invalid_chars(&raw_name);
        let safe = SafeRelativePath::parse(&filename)
            .ok()
            .filter(|path| path.components().len() == 1);
        if safe.is_none() {
            report.skipped_unsafe_filenames += 1;
            log.warning(
                "unsafe_mod_filename",
                format!("integrate: unsafe generated file name {filename:?} skipped"),
                None,
            );
            return;
        }
        let mod_folder = self
            .templates
            .family_of(template)
            .and_then(|family| family.mod_folder())
            .map(str::to_owned);
        let xml = document_to_string(&out);
        log.generated_mod_files.push(GeneratedModFile {
            filename,
            mod_folder,
            guid: guid.to_owned(),
            template: template.to_owned(),
            author,
            xml,
        });
        report.generated_files += 1;
    }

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
            let documents = parallel(files, |_| {}, |file| read_document(file));
            for (file, document) in files.iter().zip(documents) {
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
        directories.sort_by(|left, right| {
            left.0
                .to_lowercase()
                .cmp(&right.0.to_lowercase())
                .then_with(|| left.0.cmp(&right.0))
        });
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
                names.sort_by(|left, right| left.0.cmp(&right.0));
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

    /// Port of `cleanLanguage()` (lines 475-584), operating on the merged
    /// collection document (the C# re-reads `collection.xml` from disk).
    ///
    /// Builds `rarity`, `modelsCache`, `modelsCFGCache`, filters
    /// `textOriginalCache` against the whitelist and appends the surviving
    /// game texts to `textCache`. `include_texts` are the lines of
    /// `include_texts.txt`; missing files are diagnosed and treated as empty.
    ///
    /// Defect fixes: key matching uses `"->"`; textCache keeps one line per
    /// GUID with mod/skin entries taking precedence; malformed text entries
    /// and empty rarity/model values are dropped; the latest definition of an
    /// asset GUID replaces earlier rarity/model entries in the collection.
    pub fn clean_language(
        &mut self,
        collection: &Document,
        include_texts: &[String],
        log: &mut BuildLog,
    ) -> CleanReport {
        let mut report = CleanReport::default();

        // Rarity + variation model caches, resolved per asset GUID in
        // collection order. Defect fixes over the C#:
        // * empty Rarity/Filename values are skipped;
        // * when a later ModOp redefines the same asset GUID, the later
        //   definition replaces the earlier rarity and model list instead of
        //   leaving stale entries;
        // * rarity keeps one line per GUID.
        let mut rarity_models: Vec<(String, Option<String>, Vec<String>)> = Vec::new();
        let mut rarity_models_index: HashMap<String, usize> = HashMap::new();
        for asset in all_elements_named(collection, "Asset") {
            let rarity = asset_rarity(collection, asset);
            let filenames = asset_model_filenames(collection, asset);
            if rarity.is_none() && filenames.is_empty() {
                continue;
            }
            let Some(guid_node) = collection.find_path(asset, &["Values", "Standard", "GUID"])
            else {
                log.warning(
                    "rarity_model_without_guid",
                    "cleanLanguage: asset with Item/Rarity or variation Filename has no Values/Standard/GUID; skipped",
                    None,
                );
                continue;
            };
            let guid = text_trimmed(collection, guid_node);
            if guid.is_empty() {
                continue;
            }
            if let Some(&position) = rarity_models_index.get(&guid) {
                rarity_models[position].1 = rarity;
                rarity_models[position].2 = filenames;
            } else {
                rarity_models_index.insert(guid.clone(), rarity_models.len());
                rarity_models.push((guid, rarity, filenames));
            }
        }
        for (guid, rarity, _) in &rarity_models {
            if let Some(rarity) = rarity {
                self.upsert_rarity(guid, rarity);
            }
        }
        report.rarity_entries = self.rarity.len();
        for (guid, _, filenames) in &rarity_models {
            let display = self
                .global_lang
                .get(guid)
                .cloned()
                .unwrap_or_else(|| guid.clone());
            for filename in filenames {
                self.models_cache.push(format!("{guid}->{display}"));
                self.models_cfg_cache.push(format!("{guid}->{filename}"));
                report.model_entries += 1;
                report.models_cfg_entries += 1;
            }
        }
        report.rarity_entries = self.rarity.len();

        // Whitelist: hard-coded IDs, all collection GUIDs, InfoDescription,
        // SkinAssetGuid, SkinName, SkinDescription, ProductCategory and
        // include_texts.txt.
        let mut whitelist: Vec<String> = CLEAN_LANGUAGE_HARDCODED_IDS
            .iter()
            .map(|entry| (*entry).to_owned())
            .collect();
        for node in nodes_at_path(collection, &["Asset", "Values", "Standard", "GUID"]) {
            whitelist.push(text_trimmed(collection, node));
        }
        for node in nodes_at_path(
            collection,
            &["Asset", "Values", "Standard", "InfoDescription"],
        ) {
            whitelist.push(text_trimmed(collection, node));
        }
        for node in nodes_at_path(
            collection,
            &[
                "Asset",
                "Values",
                "Object",
                "Skins",
                "SkinList",
                "Item",
                "SkinAssetGuid",
            ],
        ) {
            whitelist.push(text_trimmed(collection, node));
        }
        for node in nodes_at_path(collection, &["Asset", "Values", "Skin", "SkinName"]) {
            whitelist.push(text_trimmed(collection, node));
        }
        for node in nodes_at_path(collection, &["Asset", "Values", "Skin", "SkinDescription"]) {
            whitelist.push(text_trimmed(collection, node));
        }
        for node in nodes_at_path(collection, &["Product", "ProductCategory"]) {
            whitelist.push(text_trimmed(collection, node));
        }
        whitelist.extend(include_texts.iter().cloned());
        report.whitelist_entries = whitelist.len();
        let whitelist_set: HashSet<&str> = whitelist.iter().map(String::as_str).collect();
        report.whitelist_unique = whitelist_set.len();

        // Filter textOriginalCache; keep the original order. Defect fixes:
        // * the key is the part before "->" (the C# split on '-' which only
        //   works for numeric GUIDs);
        // * entries without "->" are reported and dropped;
        // * original texts never override mod/skin entries, so textCache keeps
        //   exactly one line per GUID.
        let original = std::mem::take(&mut self.text_original_cache);
        let mut kept = Vec::new();
        for entry in original {
            let Some((key, _)) = entry.split_once("->") else {
                log.warning(
                    "malformed_text_entry",
                    format!("cleanLanguage: text cache entry without '->' dropped: {entry:?}"),
                    None,
                );
                report.dropped_texts += 1;
                continue;
            };
            if whitelist_set.contains(key) {
                kept.push(entry.clone());
                if !self.text_cache_index.contains_key(key) {
                    self.text_cache_index
                        .insert(key.to_owned(), self.text_cache.len());
                    self.text_cache.push(entry);
                }
                report.kept_texts += 1;
            } else {
                report.dropped_texts += 1;
            }
        }
        self.text_original_cache = kept;
        report
    }

    /// First half of `saveCache()` (lines 116-149): rebuild `inCache` and
    /// `outCache` from `inCacheDict`/`outCacheDict`.
    ///
    /// Format (clean, consistent):
    /// `<building text> braucht <input1 text>; <input2 text>` and
    /// `<product text> wird produziert von <producer1 text>; <producer2 text>`.
    /// All inputs/producers are listed (the C# only translated the first two
    /// list items) and the trailing `"; "` emitted for single-item entries by
    /// the C# is gone. Untranslated GUIDs fall back to the GUID itself instead
    /// of producing an empty name. Calling this method again rebuilds the
    /// lists instead of appending duplicate lines.
    pub fn prepare_save_lines(&mut self) {
        self.in_cache.clear();
        self.out_cache.clear();
        for (key, value) in self.in_cache_dict.entries().to_vec() {
            let mapping = format!("{key}->{value}");
            let names = self.translated_list(&value);
            let key_text = self.display_id(&key);
            self.in_cache.push(mapping);
            let mut line = format!("{key_text} braucht");
            if !names.is_empty() {
                line.push(' ');
                line.push_str(&names);
            }
            self.in_cache.push(line);
        }
        for (key, value) in self.out_cache_dict.entries().to_vec() {
            let mapping = format!("{key}->{value}");
            let names = self.translated_list(&value);
            let key_text = self.display_id(&key);
            self.out_cache.push(mapping);
            let mut line = format!("{key_text} wird produziert von");
            if !names.is_empty() {
                line.push(' ');
                line.push_str(&names);
            }
            self.out_cache.push(line);
        }
    }

    /// Display name for a cache GUID: translated text, or the GUID itself when
    /// no translation exists.
    fn display_id(&self, guid: &str) -> String {
        let translated = self.translate(guid);
        if translated.is_empty() {
            guid.to_owned()
        } else {
            translated.to_owned()
        }
    }

    /// Join the translated names of a `;`-separated GUID list. Empty tokens
    /// are ignored; untranslated GUIDs fall back to the GUID.
    fn translated_list(&self, value: &str) -> String {
        value
            .split(';')
            .filter(|token| !token.is_empty())
            .map(|token| self.display_id(token))
            .collect::<Vec<_>>()
            .join("; ")
    }

    /// Write the eleven `Temp` cache files: UTF-8 without BOM, CRLF, with a
    /// line break at the end.
    pub fn write_cache_files(&self, out_dir: &Path) -> Result<Vec<PathBuf>, CacheError> {
        let names = editor_cache_file_names(&self.language);
        let lists: [&Vec<String>; 11] = [
            &self.text_cache,
            &self.text_original_cache,
            &self.regions_cache,
            &self.skins_cache,
            &self.icon_cache,
            &self.guids_cache,
            &self.in_cache,
            &self.out_cache,
            &self.rarity,
            &self.models_cache,
            &self.models_cfg_cache,
        ];
        fs::create_dir_all(out_dir).map_err(|source| CacheError::io(out_dir, source))?;
        let mut files = Vec::with_capacity(names.len());
        for (name, lines) in names.iter().zip(lists) {
            let path = out_dir.join(name);
            write_line_file(&path, lines)?;
            files.push(path);
        }
        Ok(files)
    }
}

/// The eleven cache files written by `saveCache`, in the original order.
///
/// The first entry is `texts_<name>.cache` where `<name>` is the
/// `$G_LANG_NAMES` spelling of `language` (for example `"german"` →
/// `"texts_German.cache"`, `"english"` → `"texts_English.cache"`), matching
/// the observed original run (`Temp/texts_German.cache`). Case-insensitive
/// inputs (`"german"`, `"German"`, `"GERMAN"`) all map to the same canonical
/// spelling; unknown names pass through verbatim (see [`cache_language_name`]).
/// The remaining ten names are fixed and independent of the language.
pub fn editor_cache_file_names(language: &str) -> Vec<String> {
    let language = cache_language_name(language);
    vec![
        format!("texts_{language}.cache"),
        "texts_original.cache".to_owned(),
        "regions.cache".to_owned(),
        "skins.cache".to_owned(),
        "icons.cache".to_owned(),
        "guids.cache".to_owned(),
        "inputs.cache".to_owned(),
        "outputs.cache".to_owned(),
        "rarity.cache".to_owned(),
        "models.cache".to_owned(),
        "modelsCFG.cache".to_owned(),
    ]
}
