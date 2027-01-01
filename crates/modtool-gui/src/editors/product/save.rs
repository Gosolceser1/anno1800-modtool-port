//! `SAVEPRODUCT` (55985): the product as a mod.

use super::*;

/// Everything `SAVEPRODUCT` renders before writing the mod folder.
struct ProductExport {
    model: ProductModel,
    xml: String,
    /// `$GGUIDCOLLECTOR` entries of the triggers.
    collector: String,
    modtool_data: ModToolData,
    author: String,
}

impl ProductApp {
    /// `SAVEPRODUCT` (55985–56218) with the `CREATEMOD` window.
    pub(super) fn export_product(&mut self) {
        // PERFORMSAVECHECKS (55991)
        if let Some(mut state) = self.model.as_ref().map(|model| model.trigger.clone())
            && crate::data::save_tools::fill_empty_triggers(&mut state, &self.texts)
        {
            crate::editors::trigger_panel::show(&self.form, &self.resources, &state);
            if let Some(model) = self.model.as_mut() {
                model.trigger = state;
            }
        }
        status(&translate(self.lang, "Saving..."), 0);
        let Some(bundle) = self.prepare_product_export() else {
            status("", 0);
            return;
        };
        let request = match self.create_mod_request_from_bundle(&bundle) {
            Ok(request) => {
                self.last_create_request = Some(request.clone());
                request
            }
            Err(error) => {
                status("", 0);
                if self.opts.auto_save.is_none() {
                    message_box(
                        self.form.hwnd,
                        &format!("Export failed: {error}"),
                        APP_TITLE,
                        0x30,
                    );
                }
                return;
            }
        };
        if let Some(path) = self.opts.auto_save.clone() {
            status("", 0);
            if let Err(error) = std::fs::write(&path, &bundle.xml) {
                eprintln!("warning: {}: {error}", path.display());
            }
            return;
        }
        if let Some(result) = crate::windows::createmod_ui::open_create_mod(
            self.form.hwnd,
            self.lang,
            &self.resources,
            &request,
        ) {
            let app_root = request.export.layout.app_dir().to_path_buf();
            let model = &bundle.model;
            crate::data::save_tools::after_save(
                self.lang,
                &self.resources,
                &app_root,
                self.loaded.as_mut(),
                &self.texts,
                &result,
                &crate::data::save_tools::SavedMod {
                    kind: EditorKind::Product,
                    guid: &model.guid,
                    name: &model.name,
                    description_guid: model.saved_description_guid(),
                    description: &model.description,
                },
            );
        } else {
            status("", 0);
        }
    }

    /// F14 `CREATEMOD` request built from the current Product model (also the
    /// test seam verifying name, GUIDs, XML, icon and `_aw` suffix without
    /// opening the modal dialog).
    #[doc(hidden)]
    pub fn build_create_mod_request(
        &mut self,
    ) -> Result<crate::windows::createmod_ui::CreateModRequest, String> {
        let bundle = self
            .prepare_product_export()
            .ok_or_else(|| "no product loaded".to_owned())?;
        let request = self.create_mod_request_from_bundle(&bundle)?;
        self.last_create_request = Some(request.clone());
        Ok(request)
    }

    /// `SAVEPRODUCT` 56011–56015: a changed description gets its own text GUID,
    /// so the shared text of the source product is never overwritten.
    pub(super) fn allocate_changed_description_guid(&mut self) {
        let (Some(loaded), Some(model)) = (self.loaded.as_ref(), self.model.as_mut()) else {
            return;
        };
        if model.description == model.baseline_description {
            return;
        }
        let guid = match &self.exported_description {
            // Same new text as the last export, or an edit of it: keep the GUID.
            Some((guid, _)) if *guid == model.description_guid => guid.clone(),
            _ => {
                let used: Vec<u32> = model.guid.parse().into_iter().collect();
                crate::editors::product::free_guid_with_extra(
                    loaded,
                    self.allocator.as_ref(),
                    &used,
                )
            }
        };
        model.description_guid = guid.clone();
        self.exported_description = Some((guid.clone(), model.description.clone()));
        self.form.set_text("$IGUID_D", &guid);
    }

    /// `SAVEPRODUCT` 55985–56199 XML assembly (no file written).
    fn prepare_product_export(&mut self) -> Option<ProductExport> {
        self.demand_set_current();
        self.save_demand_values(); // 71753
        self.allocate_changed_description_guid();
        let model = self.model.clone()?;
        // 56062: the icon CREATEMOD copies. Without a file the old path stays.
        let icon = self
            .current_icon_path()
            .filter(|path| crate::program::game_files::fetch(Path::new(path)))
            .map(|_| product_icon_filename(&model.name));
        let loaded = self.loaded.as_ref()?;
        let mut notes: Vec<String> = Vec::new();
        // The original edits `Temp\\export\\current\\assets.xml`, a copy of the
        // loaded object with its template values (50405).
        let working_copy = crate::editors::editor_tools::read_current_asset(&self.resources)
            .and_then(|xml| modtool_core::asset_xml::Document::parse(&xml).ok());
        let (mut document, node) = match model.export_copy(loaded, working_copy) {
            Ok(copy) => copy,
            Err(error) => {
                message_box(self.form.hwnd, &error, "ERROR", 0x30);
                return None;
            }
        };
        if let Err(error) = model.write_export(&mut document, icon.as_deref()) {
            notes.push(format!("asset not complete: {error}"));
        }
        let asset_xml = match modtool_anno::splitter::serialize_asset_xml(&document, node) {
            Ok(xml) => xml,
            Err(error) => {
                message_box(
                    self.form.hwnd,
                    &format!("Export failed while serializing the asset: {error}"),
                    APP_TITLE,
                    0x30,
                );
                return None;
            }
        };
        let mod_guid = model.guid.parse::<u64>().unwrap_or(0);
        let is_new = mod_guid >= MOD_GUID_BASE;
        let mut output = String::new();
        output.push_str("<?xml version=\"1.0\"?>\n");
        let author = modtool_author(&self.resources);
        output.push_str("<ModOps>\n");
        if is_new {
            output.push_str(&format!(
                "<ModOp GUID='114341' Type=\"{}\">\n",
                modtool_core::modop_type::ADD_NEXT_SIBLING
            ));
        } else {
            output.push_str(&format!(
                "<ModOp GUID='{}' Type=\"{}\" Path=\"/\">\n",
                model.guid,
                modtool_core::modop_type::REPLACE
            ));
        }
        output.push_str(&asset_xml);
        output.push_str("\n</ModOp>\n</ModOps>\n");
        // 56041: OUTPUTTRIGGERS($OUTFILE, $GUID, "") for mod-range GUIDs.
        let mut collector = String::new();
        match crate::data::save_tools::append_export_triggers(
            &output,
            &crate::data::save_tools::ExportTriggers {
                guid: &model.guid,
                extra_guids: &[model.description_guid.as_str()],
                state: &model.trigger,
                chain_guid: None,
                reset: false,
                for_game_objects: false,
            },
            &self.texts,
            self.loaded.as_ref(),
            &self.resources,
        ) {
            Ok((xml, lint, triggers)) => {
                output = xml;
                notes.extend(lint);
                collector = triggers;
            }
            Err(error) => notes.push(format!("trigger output not written: {error}")),
        }
        // 56129–56175: warehouse lists and the global storage list.
        // A product of the game stays where the game has it: the original
        // takes it out of every list and puts it at the end again with each
        // save, and adds every product to the storage list 120055 (56163).
        let own = modtool_core::autoit::autoit_int(&model.guid) >= 1_400_000_000;
        let in_game_list = |list: &str| {
            let Some(catalog) = self.loaded.as_ref() else {
                return false;
            };
            let node = catalog.record_of(list.trim(), false);
            let Some(node) = node.and_then(|record| catalog.node_of(record)) else {
                return false;
            };
            let document = &catalog.document;
            let mut products = document.descendants_named(node, "Product");
            products.any(|product| {
                document
                    .text_content(product)
                    .is_some_and(|text| text.trim() == model.guid.trim())
            })
        };
        let rows: Vec<_> = model
            .warehouse_rows
            .iter()
            .filter(|row| own || !row.pos.trim().is_empty() || !in_game_list(&row.id))
            .cloned()
            .collect();
        let storage = !in_game_list("120055") && (own || !rows.is_empty());
        match product_list_modops(&model.guid, &rows, storage) {
            Ok(fragment) => {
                if let Some(close) = output.rfind("</ModOps>") {
                    output.insert_str(close, &fragment);
                }
            }
            Err(error) => {
                message_box(
                    self.form.hwnd,
                    &format!("Export failed: {error}"),
                    APP_TITLE,
                    0x30,
                );
                return None;
            }
        }
        // 71753 → SAVEPRODUCT 56176 → SAVEDEMANDDATA($FNAME1, ""): the
        // population demand ModOps follow the trigger fragments (56238–56309).
        match product_demand_fragment(self.demand.as_ref()) {
            Ok(fragment) => {
                if !fragment.is_empty() {
                    if let Some(close) = output.rfind("</ModOps>") {
                        output.insert_str(close, &fragment);
                    }
                }
            }
            Err(error) => notes.push(format!("demand data not written: {error}")),
        }
        // 56199: SAVEMODTOOLDATA($OUTFILE, ""): insert the <ModTool> block.
        let modtool_data = ModToolData {
            product_lists: model
                .warehouse_rows
                .iter()
                .map(|row| (row.id.clone(), row.pos.clone()))
                .collect(),
            regions: Some(region_string(
                model.regions[0],
                model.regions[1],
                model.regions[2],
                model.regions[3],
            )),
            ..base_modtool_data(&author, trigger_output_state_from_ui(&model.trigger))
        };
        crate::data::modtool_data::save(
            &mut output,
            LegacyEditor::Product,
            &modtool_data,
            &author,
            &mut notes,
        );
        // Self-check the generated ModOps XML before writing it.
        match crate::data::packaging::validate_export_modops(&output) {
            Ok(lint_notes) => notes.extend(lint_notes),
            Err(error) => {
                message_box(
                    self.form.hwnd,
                    &format!("Export failed: {error}"),
                    APP_TITLE,
                    0x30,
                );
                return None;
            }
        }
        for note in notes {
            eprintln!("note: {note}");
        }
        Some(ProductExport {
            model,
            xml: output,
            collector,
            modtool_data,
            author,
        })
    }

    fn create_mod_request_from_bundle(
        &self,
        bundle: &ProductExport,
    ) -> Result<crate::windows::createmod_ui::CreateModRequest, String> {
        let app_root = export_app_root(&self.resources, self.export_root_override.as_deref());
        ensure_export_resources(&self.resources, &app_root)?;
        let model = &bundle.model;
        let region = region_string(
            model.regions[0],
            model.regions[1],
            model.regions[2],
            model.regions[3],
        );
        let layout = export_layout(&app_root, &bundle.author);
        let mut export = ExportRequest::new(
            layout,
            LegacyEditor::Product,
            model.name.clone(),
            model.guid.clone(),
        )
        .with_description(model.description.clone(), model.saved_description_guid())
        .with_region(region)
        .with_save_xml(bundle.xml.clone());
        export.modtool = bundle.modtool_data.clone();
        if let Some(icon) = self
            .current_icon_path()
            .map(PathBuf::from)
            .filter(|path| path.is_file())
        {
            export.icon_source = Some(icon);
        }
        let mut request = crate::windows::createmod_ui::CreateModRequest::new(export);
        request.collector = bundle.collector.clone();
        apply_create_mod_install_defaults(&mut request, &self.resources, &app_root);
        Ok(request)
    }
}

/// `SAVEPRODUCT` 56129–56175: put the product into every selected warehouse
/// list and into the global storage list `120055`.
///
/// Each list gets the original add / remove / add sequence, which moves an
/// existing entry instead of duplicating it. A row with a position inserts
/// before that product.
fn product_list_modops(
    guid: &str,
    rows: &[crate::editors::product::WarehouseRow],
    storage: bool,
) -> Result<String, String> {
    fn numeric<'a>(value: &'a str, what: &str) -> Result<&'a str, String> {
        let value = value.trim();
        if !value.is_empty() && value.bytes().all(|byte| byte.is_ascii_digit()) {
            Ok(value)
        } else {
            Err(format!("invalid {what} {value:?}"))
        }
    }
    let guid = numeric(guid, "product GUID")?;
    let mut out = String::new();
    let mut entry = |list: &str, path: &str, position: &str| {
        let item = format!("<Item>\n<Product>{guid}</Product>\n</Item>\n</ModOp>\n");
        out.push_str(&format!(
            "<ModOp Type=\"{}\" GUID=\"{list}\" Path=\"{path}\">\n{item}",
            modtool_core::modop_type::ADD
        ));
        out.push_str(&format!(
            "<ModOp Type=\"{}\" GUID=\"{list}\" Path=\"{path}/Item[Product={guid}]\" />\n",
            modtool_core::modop_type::REMOVE
        ));
        if position.is_empty() {
            out.push_str(&format!(
                "<ModOp Type=\"{}\" GUID=\"{list}\" Path=\"{path}\">\n{item}",
                modtool_core::modop_type::ADD
            ));
        } else {
            out.push_str(&format!(
                "<ModOp Type=\"{}\" GUID=\"{list}\" Path=\"{path}/Item[Product='{position}']\">\n{item}",
                modtool_core::modop_type::ADD_PREV_SIBLING
            ));
        }
    };
    for row in rows {
        let list = numeric(&row.id, "warehouse list GUID")?;
        let position = match row.pos.trim() {
            "" => "",
            position => numeric(position, "warehouse list position")?,
        };
        entry(list, "/Values/ProductList/List", position);
    }
    if storage {
        entry("120055", "/Values/ProductStorageList/ProductList", "");
    }
    Ok(out)
}

/// `SAVEDEMANDDATA($FNAME1, "")` fragment for the Product export (56238–56309):
/// empty when no demand editor exists; `Err` when the working demands file is
/// unavailable (the export then proceeds without demand ModOps and notes it).
pub(super) fn product_demand_fragment(
    demand: Option<&demand::PopulationDemandEditor>,
) -> Result<String, String> {
    match demand {
        Some(demand) => Ok(demand.demand_data_plan()?.to_fragment_xml()),
        None => Ok(String::new()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn product_list_modops_uses_canonical_types() {
        let rows = [
            crate::editors::product::WarehouseRow {
                list: "Warehouse".to_owned(),
                id: "1400000002".to_owned(),
                pos: "1010017".to_owned(),
            },
            crate::editors::product::WarehouseRow {
                list: "Warehouse two".to_owned(),
                id: "1400000003".to_owned(),
                pos: String::new(),
            },
        ];
        let xml = product_list_modops("1400000001", &rows, true).unwrap();
        assert!(xml.contains("Type=\"addPrevSibling\""), "{xml}");
        assert!(!xml.contains("addprevsibling"), "{xml}");
        for old in ["Type=\"Replace\"", "Type=\"Remove\"", "Type=\"Add\""] {
            assert!(!xml.contains(old), "{old} in {xml}");
        }
    }
}
