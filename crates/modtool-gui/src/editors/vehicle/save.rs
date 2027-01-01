//! Saving a ship as a mod (`SAVEVEHICLE`, 59389).

use super::*;

pub(super) struct ExportBundle {
    guid: String,
    name: String,
    description_guid: String,
    description: String,
    output: String,
    /// Skins written into the mod of the ship.
    skins: Vec<Skin>,
    modtool: ModToolData,
    author: String,
    collector: String,
    notes: Vec<String>,
}

impl VehicleApp {
    pub(super) fn export(&mut self) {
        if self.ship.is_none() {
            return;
        }
        let _wait = WaitCursor::new();
        status(&translate(self.lang, "Saving..."), 0);
        let built = self.build_export().and_then(|bundle| {
            let request = self.create_mod_request(&bundle)?;
            Ok((bundle, request))
        });
        let (bundle, request) = match built {
            Ok(built) => built,
            Err(error) => {
                status("", 0);
                self.export_status = Some(format!("export_ok: false\nexport_error: {error}\n"));
                if self.opts.auto_save.is_none() {
                    self.warn(&format!("Export failed: {error}"));
                }
                return;
            }
        };
        self.last_create_request = Some(request.clone());
        if let Some(path) = self.opts.auto_save.clone() {
            status("", 0);
            self.export_status = Some(match fs::write(&path, &bundle.output) {
                Ok(()) => format!(
                    "export_ok: true\nexport_path: {}\nexport_notes: {:?}\n",
                    path.display(),
                    bundle.notes
                ),
                Err(error) => format!("export_ok: false\nexport_error: {error}\n"),
            });
            return;
        }
        self.save_yard();
        let Some(result) = crate::windows::createmod_ui::open_create_mod(
            self.form.hwnd,
            self.lang,
            &self.resources,
            &request,
        ) else {
            status("", 0);
            self.export_status = Some("createmod_cancelled: true\nexport_ok: false\n".to_owned());
            return;
        };
        self.export_status = Some(create_mod_export_status(&result));
        let app_root = request.export.layout.app_dir().to_path_buf();
        save_tools::after_save(
            self.lang,
            &self.resources,
            &app_root,
            self.loaded.as_mut(),
            &self.texts,
            &result,
            &SavedMod {
                kind: EditorKind::Vehicle,
                guid: &bundle.guid,
                name: &bundle.name,
                description_guid: &bundle.description_guid,
                description: &bundle.description,
            },
        );
        if let Some(ship) = self.ship.as_mut() {
            ship.source_guid = bundle.guid;
        }
    }

    /// 59404: a changed description gets a text GUID of its own, so the text
    /// of the source object stays as it is.
    fn description_for_export(&mut self) -> String {
        let text = self.form.text("$IDESC");
        let current = self.form.text("$IGUID_D").trim().to_owned();
        let changed = self
            .ship
            .as_ref()
            .is_some_and(|ship| text != ship.description && !ship.own_texts.contains(&current));
        if changed {
            let new = self.free_guid(&[&self.guid()]);
            self.form.set_text("$IGUID_D", &new);
            if let Some(ship) = self.ship.as_mut() {
                ship.own_texts.push(new);
            }
        }
        text
    }

    /// The ship as the controls show it, with the files of the mod.
    fn ship_for_export(&self, loaded: &Ship) -> Ship {
        let mut ship = form::read(&self.form, loaded, &self.projectiles);
        if self.icon_file().is_some() {
            ship.icon = product_icon_filename(&ship.name);
        }
        // OUTPUTMODEL (54613)
        ship.model_file = model_path_for_guid(
            self.loaded.as_ref(),
            self.resources.editor_files.as_deref(),
            &self.form.text("$IMODELGUID"),
        )
        .unwrap_or_default();
        ship
    }

    fn build_export(&mut self) -> Result<ExportBundle, String> {
        let description = self.description_for_export();
        let loaded = self.ship.as_ref().ok_or("no ship loaded")?;
        let catalog = self.loaded.as_ref().ok_or("no ship loaded")?;
        let ship = self.ship_for_export(&loaded.ship);
        let author = modtool_author(&self.resources);
        let mut notes = Vec::new();

        // 59418: with the changes that were made in the text editor
        let source = read_current_asset(&self.resources);
        let source = source.as_deref().unwrap_or(&loaded.asset_xml);
        let mut document = Document::parse(&modops_wrapper(&author, &ship.guid, source))
            .map_err(|error| error.to_string())?;
        const DESCRIPTION: &str = "ModOps/ModOp[1]/Asset/Values/Standard/InfoDescription";
        let mut written = ship.clone();
        if description.is_empty() && document.value(DESCRIPTION).is_none() {
            // A ship without a description stays one.
            written.description_guid.clear();
        }
        written
            .write(&mut document)
            .map_err(|error| format!("could not update the ship: {error}"))?;

        let (mut output, lint, triggers) = save_tools::append_export_triggers(
            &document.to_string(),
            &ExportTriggers {
                guid: &ship.guid,
                extra_guids: &[ship.description_guid.as_str()],
                state: &self.trigger,
                chain_guid: None,
                reset: true,
                // A trigger chosen for a ship of the game is written.
                for_game_objects: save_tools::trigger_chosen(&self.trigger, &self.game_trigger),
            },
            &self.texts,
            Some(catalog),
            &self.resources,
        )?;
        notes.extend(lint);

        // XMLSAVESHIPYARDS (59173). A ship of the game in a shipyard list
        // that is as the game has it stays there: the original takes it out
        // and puts it back with every save.
        let as_in_the_game = |yard: &modtool_features::ship::Shipyard| {
            let node = catalog.record_of(&yard.guid, false);
            let Some(node) = node.and_then(|record| catalog.node_of(record)) else {
                return false;
            };
            let document = &catalog.document;
            let ships: Vec<String> = document
                .descendants_named(node, "Vehicle")
                .filter_map(|ship| document.text_content(ship))
                .map(|guid| guid.trim().to_owned())
                .collect();
            !is_mod_guid(&ship.guid) && ships == yard.ships
        };
        let (yard, menu) = self
            .yard
            .as_ref()
            .filter(|yard| !as_in_the_game(yard))
            .and_then(|yard| yard.placement(&ship.guid))
            .unzip();
        let mut more = String::new();
        for request in yard.iter().flatten() {
            more.push_str(&request.to_xml());
            more.push('\n');
        }
        // SAVESKINS (59635). The skins a ship of the game has in the game stay
        // as they are: the original replaces each of them with every save and
        // unlocks it (59685-59687).
        let of_the_game: Vec<String> = if is_mod_guid(&ship.guid) {
            Vec::new()
        } else {
            let node = catalog.record_of(&ship.guid, false);
            let node = node.and_then(|record| catalog.node_of(record));
            node.map(|node| {
                let document = &catalog.document;
                let skins = document.descendants_named(node, "SkinAssetGuid");
                skins
                    .filter_map(|skin| document.text_content(skin))
                    .map(|guid| guid.trim().to_owned())
                    .collect()
            })
            .unwrap_or_default()
        };
        let mut skins: Vec<Skin> = Vec::new();
        for guid in &ship.skins {
            if skins.iter().any(|skin| skin.guid == *guid) || of_the_game.contains(guid) {
                continue;
            }
            match Skin::read(catalog, guid) {
                Ok(skin) => {
                    more.push_str(&skin.modop_xml()?);
                    skins.push(skin);
                }
                Err(error) => notes.push(format!("skin {guid}: {error}")),
            }
        }
        let end = output
            .rfind("</ModOps>")
            .ok_or("the exported document has no <ModOps>")?;
        output.insert_str(end, &more);

        // SAVEMODTOOLDATA (59572)
        let modtool = ModToolData {
            menu_string: menu,
            ..base_modtool_data(&author, trigger_output_state_from_ui(&self.trigger))
        };
        crate::data::modtool_data::save(
            &mut output,
            LegacyEditor::Vehicle,
            &modtool,
            &author,
            &mut notes,
        );
        // 59583
        save_tools::add_name_comments(&self.resources, &mut output);
        notes.extend(crate::data::packaging::validate_export_modops(&output)?);
        Ok(ExportBundle {
            guid: ship.guid,
            name: self.form.text("$INAME"),
            description_guid: ship.description_guid,
            description,
            output,
            skins,
            modtool,
            author,
            collector: triggers,
            notes,
        })
    }

    /// The PNG file of the current icon (`$CURRENTICON`), if there is one.
    fn icon_file(&self) -> Option<PathBuf> {
        let icon = self.current_icon.as_deref()?;
        crate::editors::object_icon::resolve_icon_path(&self.resources, icon).filter(|path| {
            path.extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("png"))
                && crate::program::game_files::fetch(path)
        })
    }

    fn create_mod_request(
        &self,
        bundle: &ExportBundle,
    ) -> Result<crate::windows::createmod_ui::CreateModRequest, String> {
        let app_root = export_app_root(&self.resources, self.export_root_override.as_deref());
        ensure_export_resources(&self.resources, &app_root)?;
        let name = match bundle.name.trim() {
            "" => &bundle.guid,
            _ => &bundle.name,
        };
        let mut export = ExportRequest::new(
            export_layout(&app_root, &bundle.author),
            LegacyEditor::Vehicle,
            name.clone(),
            bundle.guid.clone(),
        )
        .with_description(bundle.description.clone(), bundle.description_guid.clone())
        .with_region("")
        .with_save_xml(bundle.output.clone());
        export.modtool = bundle.modtool.clone();
        export.icon_source = self.icon_file();

        let graphics = app_root.join("modgraphics");
        let mut texts = Vec::new();
        for skin in &bundle.skins {
            for (guid, source) in skin.texts() {
                let text = self.texts.text_for_id(&source);
                if text != source {
                    texts.push((guid, text));
                }
            }
            export.extra_resources.extend(skin.resources(&graphics));
        }
        if !texts.is_empty() {
            export
                .languages
                .get_or_insert_default()
                .extra_entries
                .extend(texts);
        }
        let mut request = crate::windows::createmod_ui::CreateModRequest::new(export);
        request.collector = bundle.collector.clone();
        request.install.has_skins = !bundle.skins.is_empty();
        apply_create_mod_install_defaults(&mut request, &self.resources, &app_root);
        attach_export_model(&mut request, &app_root, false);
        Ok(request)
    }

    /// The request of the save window without opening it.
    #[doc(hidden)]
    pub fn build_create_mod_request(
        &mut self,
    ) -> Result<crate::windows::createmod_ui::CreateModRequest, String> {
        let bundle = self.build_export()?;
        let request = self.create_mod_request(&bundle)?;
        self.last_create_request = Some(request.clone());
        Ok(request)
    }

    fn build_report(&self) -> String {
        let ship = self
            .ship
            .as_ref()
            .map(|loaded| form::read(&self.form, &loaded.ship, &self.projectiles));
        format!(
            "editor: Vehicle (Vehicle)\nassets_loaded: {}\ntexts_entries: {}\nmain_child_windows: {}\nmodel: {ship:?}\n{}",
            self.loaded.is_some(),
            self.texts.len(),
            crate::ui::native::inspect::children(self.form.hwnd).len(),
            self.export_status.as_deref().unwrap_or(""),
        )
    }

    pub(super) fn write_report(&mut self) {
        if !std::mem::replace(&mut self.report_written, true)
            && let Some(path) = &self.opts.dump_report
            && let Err(error) = fs::write(path, self.build_report())
        {
            eprintln!("warning: {}: {error}", path.display());
        }
    }
}
