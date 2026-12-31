//! The buttons that choose objects, and the list of skins.

use super::*;

impl VehicleApp {
    /// `$BTSHOWMYITEMS`: the items that work on this ship.
    pub(super) fn show_items(&mut self) {
        let guid = self.guid();
        let chosen = self.picker_seam.picked.take().or_else(|| {
            crate::data::related::choose(self.form.hwnd, &self.icons(), &guid, Relation::Items)
        });
        if let Some(chosen) = chosen {
            self.load_search_result_guid(&chosen);
        }
    }

    /// `$BTFIXEDCARGO` (73707); with Ctrl every good can be loaded again.
    pub(super) fn pick_fixed_cargo(&mut self) {
        let guid = if control_pressed() {
            Some(String::new())
        } else {
            self.pick_one("#_pProducts", 1)
        };
        if let Some(guid) = guid {
            form::show_fixed_cargo(&self.form, &self.icons(), &guid);
        }
    }

    /// `CHECKINGREDIENTS` (66800)
    pub(super) fn pick_ingredient(&mut self, slot: &str) {
        let Some(guid) = self.pick_one("#_pProducts", -3) else {
            return;
        };
        let amount = format!("$IAMOUNT{slot}");
        self.form
            .set_text(&format!("$IINGREDIENTGUID{slot}"), &guid);
        if autoit_int(&self.form.text(&amount)) == 0 {
            self.form.set_text(&amount, "10");
        }
        form::show_costs(&self.form, &self.icons());
    }

    /// `CHECKEXPEDITION` (51902)
    pub(super) fn pick_expedition(&mut self, slot: &str) {
        let tools = Tools {
            hwnd: self.form.hwnd,
            lang: self.lang,
            resources: &self.resources,
            texts: &self.texts,
            loaded: self.loaded.as_ref(),
        };
        let Some(pick) = pick_expedition(&mut self.picker_seam, &tools) else {
            return;
        };
        self.form.set_text(&format!("$BTEXP{slot}"), &pick.label);
        if let Some(attribute) = pick.attribute {
            self.form.set_text(&format!("$IEXPGUID{slot}"), &attribute);
        }
        self.form.set_text(&format!("$IEXP{slot}"), pick.amount);
    }

    /// `$BTSHIPYARDTYPE` (73775): open a shipyard in the public editor.
    pub(super) fn pick_shipyard(&mut self) {
        let picked = self.picker_seam.picked.take().or_else(|| {
            let mods: Vec<(String, String)> = self
                .loaded
                .iter()
                .flat_map(|loaded| {
                    let assets = loaded.catalog.assets.iter().enumerate();
                    assets.filter(|(record, asset)| {
                        loaded.is_mod_record(*record) || is_mod_guid(&asset.guid)
                    })
                })
                .map(|(_, asset)| (asset.guid.clone(), asset.template.clone()))
                .collect();
            let chosen = self.tools().choose(&Choice {
                title: &translate(self.lang, "Shipyard"),
                subtitle: &translate(self.lang, "Import"),
                entries: &list_shipyard_mods(&mods),
                numsel: 1,
                checkboxes: false,
                size: (400, 300),
                sort: true,
                rows: Rows::Regions,
                pressed: false,
            });
            chosen?.into_iter().next()
        });
        if let Some(guid) = picked {
            self.load_search_result_guid(&guid);
        }
    }

    /// `$BTADDSKIN` (73652): choose from all objects with a skin template.
    pub(super) fn pick_skins(&mut self) {
        if crate::program::paths::uses_home()
            && let Some(loaded) = &self.loaded
            && let Some(editor_files) = &self.resources.editor_files
        {
            let list: String = all_skins(loaded)
                .iter()
                .map(|guid| format!("{guid} [{}].xml\r\n", self.text_for(guid)))
                .collect();
            let folder = editor_files.join("_lTemp");
            if let Err(error) =
                fs::create_dir_all(&folder).and_then(|()| fs::write(folder.join("xml.list"), list))
            {
                eprintln!("warning: {}: {error}", folder.display());
            }
        }
        let request = QuickRequest {
            show_icon: false,
            ..QuickRequest::new("_lTemp", 1).multi()
        };
        for guid in self.quick_load(&request) {
            self.add_skin(&guid);
        }
    }

    fn add_skin(&self, guid: &str) {
        self.form
            .listview_add_row("$LSKINS", &[self.text_for(guid), guid.to_owned()]);
    }

    /// `$BTCLONESKIN` (73670): ask for the name and description.
    pub(super) fn clone_skin_dialog(&mut self) {
        let Some(row) = self.form.listview_selected("$LSKINS") else {
            return;
        };
        let source = self.form.listview_cell("$LSKINS", row, 1);
        let name = self.text_for(&source);
        let description = self
            .loaded
            .as_ref()
            .and_then(|loaded| Skin::read(loaded, &source).ok())
            .and_then(|skin| skin.description_guid())
            .map(|guid| self.text_for(&guid))
            .unwrap_or_default();
        let Some((name, description)) = crate::windows::popups::ask_name_and_description(
            self.form.hwnd,
            self.lang,
            &self.resources,
            "New skin",
            (&name, &description),
            false,
        ) else {
            return;
        };
        let busy = self.tools().busy(
            &translate(self.lang, "Saving..."),
            crate::ui::form::COL_BACKCOLOR,
        );
        let result = self.clone_skin(&source, name.trim(), description.trim());
        drop(busy);
        if let Err(error) = result {
            self.warn(&error);
        }
    }

    /// `MODCLONE` (57907): the new skin becomes a mod of its own, and the ship
    /// uses it.
    pub(super) fn clone_skin(
        &mut self,
        source: &str,
        name: &str,
        description: &str,
    ) -> Result<(), String> {
        let clean = clean_string(name, 1);
        let (Some(loaded), false) = (self.loaded.as_ref(), clean.is_empty()) else {
            return Ok(());
        };
        let ship_guid = self.guid();
        let ship_text = self.form.text("$IGUID_D");
        let guid = self.free_guid(&[&ship_guid, &ship_text]);
        let name_guid = self.free_guid(&[&ship_guid, &ship_text, &guid]);
        let text_guid = self.free_guid(&[&ship_guid, &ship_text, &guid, &name_guid]);
        let mut skin = Skin::read(loaded, source)?;
        skin.make_clone([&guid, &name_guid, &text_guid], name)?;
        let app_root = export_app_root(&self.resources, self.export_root_override.as_deref());
        let folder = format!("{}skin_{clean}", export_layout(&app_root, "").sorter());
        let author = modtool_author(&self.resources).replace("--", "-");
        let xml = format!(
            "<?xml version=\"1.0\"?>\n<!-- Author: {author} -->\n<ModOps>\n{}</ModOps>\n",
            skin.modop_xml()?
        );
        write_object_mod(
            &app_root.join("new_mods").join(&folder),
            "Skin",
            xml.as_bytes(),
            &guid,
            name,
            &[(&name_guid, name), (&text_guid, description)],
        )?;
        for (id, text) in [(&guid, name), (&name_guid, name), (&text_guid, description)] {
            self.texts.insert(id, text);
        }
        save_tools::pick_up_mod(
            &self.resources,
            &app_root,
            self.loaded.as_mut(),
            &folder,
            &guid,
            name,
        );
        self.add_skin(&guid);
        let last = self.form.listview_count("$LSKINS") - 1;
        self.form.listview_click("$LSKINS", last);
        Ok(())
    }
}
