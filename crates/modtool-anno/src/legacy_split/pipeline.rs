//! "The run itself."

use modtool_core::xml::read_xml_document;

use super::*;

/// Run the full legacy pipeline, reading `options.source.assets` from disk.
pub fn run_legacy_split(
    options: &LegacySplitOptions,
) -> Result<LegacySplitSummary, LegacySplitError> {
    if !options.source.assets.is_file() {
        return Err(LegacySplitError::MissingSource(
            options.source.assets.clone(),
        ));
    }
    let bytes = fs::read(&options.source.assets).map_err(|source| LegacySplitError::Io {
        path: options.source.assets.clone(),
        source,
    })?;
    let assets = Document::parse_bytes(&bytes).map_err(|source| LegacySplitError::XmlFile {
        path: options.source.assets.clone(),
        source,
    })?;
    if assets.root_element().is_none() {
        return Err(LegacySplitError::MissingRoot(options.source.assets.clone()));
    }
    run_pipeline(options, &assets)
}

fn run_pipeline(
    options: &LegacySplitOptions,
    assets: &Document,
) -> Result<LegacySplitSummary, LegacySplitError> {
    // ---- validate and parse every input before touching the output root ----
    for required in [&options.source.templates, &options.source.properties] {
        if !required.is_file() {
            return Err(LegacySplitError::MissingSource(required.clone()));
        }
    }
    if let Some(texts) = &options.source.texts
        && !texts.is_file()
    {
        return Err(LegacySplitError::MissingSource(texts.clone()));
    }
    let templates = options.templates.load()?;
    let templates_doc = read_xml_document(&options.source.templates)?;
    let properties_doc = read_xml_document(&options.source.properties)?;
    let translator = match &options.source.texts {
        Some(path) => read_translator(&read_xml_document(path)?),
        None => HashMap::new(),
    };
    let property_names = read_property_names(&properties_doc);

    let out = validate_output_root(&options.out_dir, &options.source)?;
    let targets = match &options.modtool {
        Some(targets) => Some(validate_modtool_targets(targets)?),
        None => None,
    };
    let replaced = prepare_output_root(&out, options.overwrite)?;
    let (sibling_root, collection_path) = match targets {
        Some((sibling, collection)) => (Some(sibling), collection),
        None => (None, None),
    };

    let mut pipeline = Pipeline {
        options,
        out: &out,
        templates: &templates,
        translator: &translator,
        templates_doc: &templates_doc,
        properties_doc: &properties_doc,
        property_names: &property_names,
        sibling_root,
        collection_path,
        summary: LegacySplitSummary {
            output_root_replaced: replaced,
            ..LegacySplitSummary::default()
        },
        top_level: BTreeMap::new(),
        base_level: BTreeMap::new(),
    };
    pipeline.run(assets)?;
    Ok(pipeline.summary)
}

/// Support state for one run. Mirrors the C# static fields (`modtool_out`,
/// `modtool_templates_list`, `translator`, `prop_result`, `assets`) plus the
/// output file lists that C# re-read from disk with `FileList`.
struct Pipeline<'a> {
    options: &'a LegacySplitOptions,
    out: &'a Path,
    templates: &'a [String],
    translator: &'a HashMap<String, String>,
    templates_doc: &'a Document,
    properties_doc: &'a Document,
    property_names: &'a HashSet<String>,
    sibling_root: Option<PathBuf>,
    collection_path: Option<PathBuf>,
    summary: LegacySplitSummary,
    /// Top-level `*.xml` files, sorted. C# wrote and read them again in every
    /// round; here only the last one writes them.
    top_level: BTreeMap<String, Vec<u8>>,
    /// Files in `<out>/BaseAssetGUID/`, sorted.
    base_level: BTreeMap<String, Vec<u8>>,
}

/// An asset chosen by the template list.
struct Selected {
    asset: NodeId,
    guid: String,
    file_name: String,
    /// It has a `BaseAssetGUID`.
    derived: bool,
    /// Additional folders beside `<out>`.
    folders: Vec<&'static str>,
}

/// [`progress::parallel`] that reports `message` for the progress window.
fn parallel<T: Sync, R: Send>(items: &[T], message: &str, work: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let status = |done| progress::report("", message, done, items.len());
    progress::parallel(items, status, work)
}

impl Pipeline<'_> {
    fn warn(&mut self, message: impl Into<String>) {
        self.summary.warnings.push(message.into());
    }

    fn run(&mut self, assets: &Document) -> Result<(), LegacySplitError> {
        self.extract(assets)?;
        self.merge_templates()?;
        if self.options.fix {
            self.fix_dependencies()?;
        }
        self.format_top_level()?;
        Ok(())
    }

    // -- extract_assets + xmlSaveToFolders --------------------------------

    fn extract(&mut self, assets: &Document) -> Result<(), LegacySplitError> {
        let _root = assets
            .root_element()
            .ok_or_else(|| LegacySplitError::MissingRoot(self.options.source.assets.clone()))?;
        // C# creates this folder unconditionally, even for -g (line 632).
        let base_dir = self.out.join(BASE_ASSET_FOLDER);
        fs::create_dir_all(&base_dir).map_err(|source| LegacySplitError::Io {
            path: base_dir,
            source,
        })?;

        let guid_only = self
            .options
            .guid_only
            .as_deref()
            .filter(|guid| !guid.is_empty());
        if let Some(guid) = guid_only {
            let mut visited = HashSet::new();
            self.extract_guid_only(assets, guid, &mut visited)?;
            return Ok(());
        }

        let mut selected: Vec<Selected> = Vec::new();
        for asset in asset_definitions(assets) {
            self.summary.assets_scanned += 1;
            let template = self.asset_text(assets, asset, &["Template"]);
            let base_guid = self.asset_text(assets, asset, &["BaseAssetGUID"]);
            let guid = self.asset_text(assets, asset, &["Values", "Standard", "GUID"]);
            if !selects_asset(&template, &base_guid, self.templates) {
                continue;
            }
            self.summary.assets_matched += 1;
            let mut name = self.asset_text(assets, asset, &["Values", "Standard", "Name"]);
            if name.is_empty() {
                name = guid.clone();
            }
            if guid.is_empty() {
                self.warn(format!(
                    "asset with template {template:?} matched but has no Values/Standard/GUID; skipped (C# wrote nothing)"
                ));
                continue;
            }
            let file_name = make_file_name(&guid, &name, Some(self.translator));
            // xmlSaveToFolders is called for top-level saves in normal mode
            // only (extract_assets lines 714-715).
            let folders = if self.sibling_root.is_some() && base_guid.is_empty() {
                modtool_folders_for_template(&template)
            } else {
                Vec::new()
            };
            let known = if base_guid.is_empty() {
                self.summary.extracted_top_level += 1;
                self.top_level.insert(file_name.clone(), Vec::new())
            } else {
                self.summary.extracted_base_asset += 1;
                self.base_level.insert(file_name.clone(), Vec::new())
            };
            if known.is_some() {
                self.warn(format!(
                    "duplicate output file name {file_name:?}; the later asset overwrote the earlier one"
                ));
                selected.retain(|earlier| {
                    earlier.file_name != file_name || earlier.derived == base_guid.is_empty()
                });
            }
            self.summary.sibling_folder_writes += folders.len();
            selected.push(Selected {
                asset,
                guid,
                file_name,
                derived: !base_guid.is_empty(),
                folders,
            });
        }
        let written = parallel(&selected, "Extracting...", |item| {
            let wrapper = build_asset_wrapper(assets, item.asset, &item.guid)?;
            let bytes = serialize_legacy_document(&wrapper).into_bytes();
            let name = &item.file_name;
            if item.derived {
                write_relative_file(self.out, &format!("{BASE_ASSET_FOLDER}/{name}"), &bytes)?;
            }
            for folder in &item.folders {
                if let Some(root) = &self.sibling_root {
                    write_relative_file(root, &format!("{folder}/{name}"), &bytes)?;
                }
            }
            Ok::<_, LegacySplitError>(bytes)
        });
        for (item, bytes) in selected.into_iter().zip(written) {
            let files = match item.derived {
                true => &mut self.base_level,
                false => &mut self.top_level,
            };
            files.insert(item.file_name, bytes?);
        }
        Ok(())
    }

    /// C# `extract_assets(xmlSourceFile, guidonly)` recursion (lines 633-668).
    /// `-g` ignores the template list and never calls `xmlSaveToFolders`.
    fn extract_guid_only(
        &mut self,
        assets: &Document,
        guid: &str,
        visited: &mut HashSet<String>,
    ) -> Result<(), LegacySplitError> {
        let Some(asset) = find_asset_by_guid(assets, guid) else {
            self.warn(format!(
                "GUID {guid:?} not found in assets.xml; nothing extracted"
            ));
            return Ok(());
        };
        if !visited.insert(guid.to_owned()) {
            self.warn(format!(
                "BaseAssetGUID cycle detected at GUID {guid}; stopping recursion"
            ));
            return Ok(());
        }
        self.summary.assets_matched += 1;
        let base_guid = self.asset_text(assets, asset, &["BaseAssetGUID"]);
        let mut name = self.asset_text(assets, asset, &["Values", "Standard", "Name"]);
        let asset_guid = self.asset_text(assets, asset, &["Values", "Standard", "GUID"]);
        if name.is_empty() {
            name = asset_guid.clone();
        }
        if asset_guid.is_empty() {
            self.warn(format!(
                "GUID lookup {guid:?} matched an asset without Values/Standard/GUID; skipped"
            ));
            return Ok(());
        }
        let file_name = make_file_name(&asset_guid, &name, Some(self.translator));
        let wrapper = build_asset_wrapper(assets, asset, &asset_guid)?;
        let bytes = serialize_legacy_document(&wrapper).into_bytes();
        if !base_guid.is_empty() {
            self.save_base_wrapper(&file_name, bytes)?;
            if self.options.fix {
                self.extract_guid_only(assets, &base_guid, visited)?;
            }
        } else {
            self.top_level.insert(file_name, bytes);
            self.summary.extracted_top_level += 1;
        }
        Ok(())
    }

    fn asset_text(&self, assets: &Document, asset: NodeId, path: &[&str]) -> String {
        // C# read these fields with `xmlGetValue(clone, "//...")`, so a
        // same-named element nested inside another property could win over the
        // asset's own child. Fixed: read the direct asset child path.
        direct_asset_text(assets, asset, path)
    }

    fn save_base_wrapper(
        &mut self,
        file_name: &str,
        bytes: Vec<u8>,
    ) -> Result<(), LegacySplitError> {
        write_relative_file(
            self.out,
            &format!("{BASE_ASSET_FOLDER}/{file_name}"),
            &bytes,
        )?;
        self.base_level.insert(file_name.to_owned(), bytes);
        self.summary.extracted_base_asset += 1;
        Ok(())
    }

    // -- Main lines 350-409: template + properties merge -------------------

    fn merge_templates(&mut self) -> Result<(), LegacySplitError> {
        // C# `FileList(modtool_out)` at line 343: top-level *.xml only, so
        // BaseAssetGUID files are not rebuilt here.
        let files: Vec<_> = self.top_level.iter().collect();
        let templates = template_properties(self.templates_doc);
        let defaults = property_defaults(self.properties_doc);
        let merged = parallel(&files, "Merging...", |(name, bytes)| {
            self.merge_template(name, bytes, &templates, &defaults)
        });
        for (file, result) in self.top_level.values_mut().zip(merged) {
            let (merged, warnings) = result?;
            if let Some(merged) = merged {
                *file = merged;
                self.summary.merged_template_assets += 1;
            }
            self.summary.warnings.extend(warnings);
        }
        Ok(())
    }

    /// Rebuild one asset of the fixlist from its template, the property
    /// defaults and its own values. Returns its new text, if it was one, and
    /// warnings.
    fn merge_template(
        &self,
        file_name: &str,
        bytes: &[u8],
        templates: &HashMap<String, NodeId>,
        defaults: &HashMap<String, NodeId>,
    ) -> Result<(Option<Vec<u8>>, Vec<String>), LegacySplitError> {
        let document = self.parse(file_name, bytes)?;
        let skipped = |reason: &str| {
            let warning = format!("{file_name}: {reason}; template merge skipped");
            Ok((None, vec![warning]))
        };
        let Some(root) = document.root_element() else {
            return skipped("has no root element");
        };
        // C# lines 367-368 dereference both nodes without checks.
        let text = |path: &[&str]| {
            find_path_from_root(&document, root, path)
                .map(|node| csharp_inner_text(&document, node))
        };
        let (Some(template), Some(guid)) = (
            text(&["Asset", "Template"]),
            text(&["Asset", "Values", "Standard", "GUID"]),
        ) else {
            return skipped("missing //Asset/Template or //Asset/Values/Standard/GUID");
        };
        // C# `fixlist.Contains(innerText)` is an exact comparison.
        if !FIXLIST.contains(&template.as_str()) {
            return Ok((None, Vec::new()));
        }

        let mut warnings = Vec::new();
        let mut base = build_merge_base(&guid, &template)?;
        let values = find_path_anywhere(&base, &["Asset", "Values"]).ok_or_else(|| {
            XmlError::InvalidOperation("merge base has no Asset/Values".to_owned())
        })?;
        // C#: XElement properties = //Template[Name='...']/Properties;
        // Values.Add(properties.Nodes()).
        match templates.get(&template) {
            Some(&properties) => import_children(&mut base, self.templates_doc, properties, values)?,
            None => warnings.push(format!(
                "{file_name}: template {template:?} not found in templates.xml (missing Properties); rebuilding from defaults and asset values only"
            )),
        }
        // C# lines 385-407: fill missing children of every top-level Values
        // property from properties.xml DefaultValues/<Name>.
        self.fill_property_defaults(&mut base, values, defaults)?;
        let report = fix_file(&mut base, &document)?;
        warnings.extend(
            report
                .warnings
                .into_iter()
                .map(|warning| format!("{file_name}: {warning}")),
        );
        let bytes = serialize_legacy_document(&base).into_bytes();
        Ok((Some(bytes), warnings))
    }

    fn parse(&self, file_name: &str, bytes: &[u8]) -> Result<Document, LegacySplitError> {
        Document::parse_bytes(bytes).map_err(|source| LegacySplitError::XmlFile {
            path: self.out.join(file_name),
            source,
        })
    }

    /// C# lines 385-407. Iterates the template properties that now sit under
    /// `Values`; the C# loop ran on `Values.ChildNodes` after an XDocument
    /// round-trip, so only element children were seen.
    fn fill_property_defaults(
        &self,
        base: &mut Document,
        values: NodeId,
        defaults: &HashMap<String, NodeId>,
    ) -> Result<(), XmlError> {
        let properties = self.properties_doc;
        let property_children: Vec<NodeId> = base.child_elements(values).collect();
        for property in property_children {
            let Some(property_name) = base.name(property).map(str::to_owned) else {
                continue;
            };
            let Some(&defaults) = defaults.get(&property_name) else {
                continue;
            };
            // C# checks each default child against the *original* children of
            // the property element; defaults added earlier in this loop do not
            // suppress later same-named defaults.
            let existing_names: HashSet<String> = base
                .child_elements(property)
                .filter_map(|child| base.name(child).map(str::to_owned))
                .collect();
            let default_children: Vec<NodeId> = properties.child_elements(defaults).collect();
            for default_child in default_children {
                let Some(default_name) = properties.name(default_child) else {
                    continue;
                };
                if existing_names.contains(default_name) {
                    continue;
                }
                if let Some(cloned) = import_node(base, properties, default_child)? {
                    base.append_child(property, cloned)?;
                }
            }
        }
        Ok(())
    }

    // -- Main lines 410-443: -f dependency fixing ---------------------------

    fn fix_dependencies(&mut self) -> Result<(), LegacySplitError> {
        let mut pending: Vec<(String, String)> = Vec::new();
        let base_level = std::mem::take(&mut self.base_level);
        for (file_name, bytes) in &base_level {
            // C# `if (text3.Contains("PaMSy")) continue;` (line 418). The
            // check is on the full BaseAssetGUID path; the filename contains
            // the GUID and display name.
            if file_name.contains("PaMSy") {
                continue;
            }
            let derived = self.parse(file_name, bytes)?;
            let Some(root) = derived.root_element() else {
                self.warn(format!(
                    "{file_name}: raw BaseAssetGUID file has no root element; not fixed"
                ));
                continue;
            };
            let Some(base_guid) = find_path_from_root(&derived, root, &["Asset", "BaseAssetGUID"])
                .map(|node| csharp_inner_text(&derived, node))
            else {
                self.warn(format!(
                    "{file_name}: no Asset/BaseAssetGUID element; not fixed"
                ));
                continue;
            };
            if base_guid.is_empty() {
                self.warn(format!("{file_name}: BaseAssetGUID is empty; not fixed"));
                continue;
            }
            pending.push((file_name.clone(), base_guid));
        }

        // Deliberate fix for C#'s single pass: C# listed `BaseAssetGUID` files
        // in directory order and could only fix a derived asset when its base
        // top-level file had already been written. Repeat until no further
        // base becomes available so multi-hop chains resolve regardless of
        // filename order. A cycle or truly missing base ends the loop with
        // warnings instead of silently dropping the derived asset.
        let total = pending.len();
        let mut done = 0;
        loop {
            let mut progress = false;
            let mut remaining: Vec<(String, String)> = Vec::new();
            for (file_name, base_guid) in pending.drain(..) {
                // C# `Directory.GetFiles(modtool_out, baseGuid + " [*.xml")`
                // matches top-level files whose names start with "<GUID> [".
                let prefix = format!("{base_guid} [");
                let base = (self.top_level.range(prefix.clone()..))
                    .take_while(|(name, _)| name.starts_with(&prefix))
                    .find(|(name, _)| name.to_ascii_lowercase().ends_with(".xml"));
                let Some((base_file, base)) = base else {
                    remaining.push((file_name, base_guid));
                    continue;
                };
                done += 1;
                progress::report("", &file_name, done, total);
                let derived = self.parse(&file_name, &base_level[&file_name])?;
                let mut base = self.parse(base_file, base)?;
                let report = fix_file(&mut base, &derived)?;
                for warning in report.warnings {
                    self.warn(format!("{file_name}: {warning}"));
                }
                // C# target: modtool_out\\<BaseAssetGUID filename>, i.e. the
                // derived asset lands at the top level under its own name.
                let bytes = serialize_legacy_document(&base).into_bytes();
                self.top_level.insert(file_name, bytes);
                self.summary.fixed_dependencies += 1;
                progress = true;
            }
            if remaining.is_empty() {
                break;
            }
            if !progress {
                for (file_name, base_guid) in remaining {
                    self.warn(format!(
                        "{file_name}: base file for GUID {base_guid} was not produced in the output; dependency not fixed"
                    ));
                }
                break;
            }
            pending = remaining;
        }
        Ok(())
    }

    // -- formatXML (+ -m collection, -t move) --------------------------------

    fn format_top_level(&mut self) -> Result<(), LegacySplitError> {
        // C# `array = FileList(modtool_out)` after -f: every top-level xml
        // file, including the fixed derived ones, but not BaseAssetGUID files.
        let files: Vec<(String, Vec<u8>)> =
            std::mem::take(&mut self.top_level).into_iter().collect();
        let collect = self.collection_path.is_some();
        let formatted = parallel(&files, "Formatting...", |(name, bytes)| {
            let mut document = self.parse(name, bytes)?;
            let report = format_document(
                &mut document,
                self.options.comments,
                self.property_names,
                self.translator,
            )?;
            let bytes = serialize_legacy_document(&document).into_bytes();
            write_relative_file(self.out, name, &bytes)?;
            Ok::<_, LegacySplitError>((report, collect.then_some(document)))
        });

        let mut collection = match collect {
            true => Some(Document::parse("<ModOps></ModOps>")?),
            false => None,
        };
        for ((file_name, _), result) in files.iter().zip(formatted) {
            let (report, document) = result?;
            self.summary.comments_inserted += report.comments_inserted;
            self.summary.vector_elements_removed += report.vector_elements_removed;
            self.summary.ingredients_added += report.ingredients_added;
            self.summary.formatted_files += 1;
            // C# lines 942-948: append the formatted //ModOp to collection.
            if let (Some(collection), Some(document)) = (collection.as_mut(), document) {
                match find_path_anywhere(&document, &["ModOp"]) {
                    Some(modop) => {
                        if let Some(cloned) = import_node(collection, &document, modop)? {
                            let root = collection.root_element().ok_or_else(|| {
                                XmlError::InvalidOperation(
                                    "collection document has no ModOps root".to_owned(),
                                )
                            })?;
                            collection.append_child(root, cloned)?;
                            self.summary.collection_modops += 1;
                        }
                    }
                    None => self.warn(format!("{file_name}: no //ModOp to add to collection.xml")),
                }
            }
            // C# lines 949-953: after saving and collecting, move into the
            // template folder.
            if self.options.template_folders {
                self.move_to_template_folder(file_name, report.template.as_deref())?;
            }
        }
        if let (Some(collection), Some(path)) = (collection, self.collection_path.clone()) {
            if let Some(parent) = path.parent()
                && !parent.as_os_str().is_empty()
            {
                fs::create_dir_all(parent).map_err(|source| LegacySplitError::Io {
                    path: parent.to_path_buf(),
                    source,
                })?;
            }
            save_legacy_document(&collection, &path)?;
        }
        Ok(())
    }

    fn move_to_template_folder(
        &mut self,
        file_name: &str,
        template: Option<&str>,
    ) -> Result<(), LegacySplitError> {
        let Some(template) = template else {
            self.warn(format!(
                "{file_name}: //Asset/Template is missing; -t left the file in the output folder"
            ));
            return Ok(());
        };
        if template.is_empty() {
            // C# would create `<out>` and try File.Move onto itself (crash).
            self.warn(format!(
                "{file_name}: //Asset/Template is empty; -t left the file in the output folder"
            ));
            return Ok(());
        }
        let safe = SafeRelativePath::parse(template)
            .map_err(|_| LegacySplitError::UnsafeTemplateFolder(template.to_owned()))?;
        if safe.components().len() != 1 {
            // C# concatenated the template into a path, allowing separators.
            return Err(LegacySplitError::UnsafeTemplateFolder(template.to_owned()));
        }
        let directory = self.out.join(safe.as_path());
        fs::create_dir_all(&directory).map_err(|source| LegacySplitError::Io {
            path: directory.clone(),
            source,
        })?;
        let source_path = self.out.join(file_name);
        let target = directory.join(file_name);
        if target.exists() {
            // File.Move throws when the destination exists.
            return Err(LegacySplitError::Io {
                path: target,
                source: std::io::Error::new(
                    std::io::ErrorKind::AlreadyExists,
                    "template folder target already exists",
                ),
            });
        }
        fs::rename(&source_path, &target).map_err(|source| LegacySplitError::Io {
            path: target,
            source,
        })?;
        self.summary.template_folder_moves += 1;
        Ok(())
    }
}
