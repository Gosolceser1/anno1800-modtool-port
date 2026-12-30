//! Objects of the game and of ModTool.

use super::*;

impl EditorCache {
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
}
