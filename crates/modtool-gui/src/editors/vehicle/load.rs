//! Loading a ship and keeping it between two starts.

use super::*;
use crate::editors::product::find_text_element;

impl VehicleApp {
    /// Load the requested ship, otherwise the default one or the first ship of
    /// the catalog.
    pub(super) fn bind_default(&mut self) {
        self.load_yard();
        let Some(loaded) = self.loaded.as_ref() else {
            return;
        };
        let requested = self
            .opts
            .guid
            .clone()
            .or_else(|| std::env::var("MODTOOL_GUID").ok())
            .or_else(|| save_tools::last_object(&self.resources, EditorKind::Vehicle))
            .unwrap_or_else(|| DEFAULT_SHIP.to_owned());
        let guid = [requested.as_str(), DEFAULT_SHIP]
            .into_iter()
            .find(|guid| loaded.find_object(guid).is_some())
            .or_else(|| {
                let mut assets = loaded.catalog.assets.iter();
                let ship =
                    assets.find(|asset| VEHICLE_TEMPLATES.contains(&asset.template.as_str()));
                ship.map(|asset| asset.guid.as_str())
            })
            .unwrap_or(&requested)
            .to_owned();
        if self.load_ship(&guid) {
            self.load_quick_state();
        }
    }

    /// `LOADVEHICLEXML` (58927)
    pub(super) fn load_ship(&mut self, guid: &str) -> bool {
        let _wait = WaitCursor::new();
        let Some(loaded) = self.loaded.as_ref() else {
            return false;
        };
        let read = || -> Result<(String, Ship), String> {
            let (document, node) = asset_copy(loaded, guid)?;
            let xml = serialize_asset_xml(&document, node).map_err(|error| error.to_string())?;
            let ship = Document::parse(&xml)
                .ok()
                .and_then(|document| Ship::read(&document))
                .ok_or_else(|| format!("{guid}: this is not a ship."))?;
            Ok((xml, ship))
        };
        match read() {
            Ok((asset_xml, ship)) => {
                self.show_ship(asset_xml, ship);
                true
            }
            Err(error) => {
                message_box(self.form.hwnd, &error, "ERROR", 0x30);
                false
            }
        }
    }

    /// `__LOADVEHICLEXML` (58960) and the steps after it.
    fn show_ship(&mut self, asset_xml: String, ship: Ship) {
        let guid = ship.guid.clone();
        let editor_files = self.resources.editor_files.clone();
        write_current_asset(&self.resources, &guid, &asset_xml);
        crate::windows::model_viewer::show_object(&self.resources, &self.texts, &guid, 5);

        self.trigger = TriggerState {
            bind: crate::editors::trigger_panel::bound(),
            ..TriggerState::default()
        };
        if crate::program::paths::uses_home()
            && let Some(trigger) = save_tools::find_triggers(
                self.form.hwnd,
                self.lang,
                &self.resources,
                &self.texts,
                &guid,
                &self.trigger,
                AssetPoolScope::Default,
                false,
            )
        {
            self.trigger = trigger;
        }
        self.game_trigger = self.trigger.clone();
        // LOADMODTOOLDATA (48852)
        if let Some(block) = save_tools::load_modtool_block(editor_files.as_deref(), &guid) {
            save_tools::show_modtool_block(&self.form, self.lang, &block);
            if let Some(state) = &block.data.trigger_state {
                self.trigger = trigger_state_from_output(state, &self.texts);
                self.trigger.bind = crate::editors::trigger_panel::bound();
            }
        }

        let name = match self.text_for(&guid) {
            name if (name.is_empty() || name == guid) && !ship.name.is_empty() => ship.name.clone(),
            name => name,
        };
        let mut own_texts = Vec::new();
        let (description_guid, description) = if ship.description_guid.is_empty() {
            let new = self.free_guid(&[&guid]);
            self.texts.insert(&new, "");
            own_texts.push(new.clone());
            (new, String::new())
        } else {
            let text = self.description_text(&ship.description_guid);
            (ship.description_guid.clone(), text)
        };
        let model = match self.loaded.as_ref() {
            Some(loaded) if !ship.model_file.is_empty() => {
                model_guid_for_file(loaded, editor_files.as_deref(), &ship.model_file)
            }
            _ => None,
        };
        form::show(&self.form, &ship, &self.projectiles, &self.icons());
        form::show_model(&self.form, &self.texts, &model.unwrap_or_default());
        show_guid(&self.form, &guid);
        self.form.set_text("$IGUID_D", &description_guid);
        self.form.set_text("$INAME", &name);
        self.form.set_text("$IDESC", &description);
        self.current_icon = Some(ship.icon.clone()).filter(|icon| !icon.is_empty());
        self.ship = Some(Loaded {
            asset_xml,
            source_guid: guid.clone(),
            ship,
            description: self.form.text("$IDESC"),
            own_texts,
        });
        self.draw_icon();
        crate::editors::trigger_panel::show(&self.form, &self.resources, &self.trigger);
        self.update_auto_cargo();
        self.form.set_text("$LBAPPTITLE", "");
        self.bound_once = true;
        if crate::program::paths::uses_home() {
            let home = crate::program::paths::home(&self.resources);
            save_tools::remember_last_object(&home, EditorKind::Vehicle, &guid);
        }
        // LOADGENERAL (52075)
        self.form.set_focus_var("$DEFIMPORT");
        // The changes of the fields above are not the user's.
        let _ = drain_events();
        self.add_to_history(&guid);
    }

    /// The text of a description; texts of a mod may be in its `<Text>`.
    pub(super) fn description_text(&self, guid: &str) -> String {
        let text = self.text_for(guid);
        if text != guid {
            return text;
        }
        self.loaded
            .as_ref()
            .and_then(|loaded| {
                let node = find_text_element(loaded, guid)?;
                Some(loaded.document.text_content(node)?.into_owned())
            })
            .unwrap_or_default()
    }

    pub(super) fn draw_icon(&self) {
        let icon = self.current_icon.as_deref().unwrap_or_default();
        self.icons().update_icon(&self.form, icon, DEFAULT_BACKDROP);
    }

    /// `LOADSHIPYARDS` (59157): the list of the last saved ship, otherwise the
    /// game's sailing shipyard.
    fn load_yard(&mut self) {
        let saved = if crate::program::paths::uses_home() {
            fs::read(self.last_yard_path())
                .ok()
                .and_then(|bytes| Document::parse_bytes(&bytes).ok())
                .and_then(|document| Shipyard::read(&document, ""))
        } else {
            None
        };
        self.yard = saved.or_else(|| {
            let (document, node) = asset_copy(self.loaded.as_ref()?, DEFAULT_SHIPYARD).ok()?;
            let xml = serialize_asset_xml(&document, node).ok()?;
            Shipyard::read(&Document::parse(&xml).ok()?, DEFAULT_SHIPYARD)
        });
    }

    fn last_yard_path(&self) -> PathBuf {
        crate::program::paths::home(&self.resources).join("Temp/last_yard.xml")
    }

    /// `SAVESHIPYARDS` (59215)
    pub(super) fn save_yard(&self) {
        let (Some(yard), true) = (self.yard.as_ref(), crate::program::paths::uses_home()) else {
            return;
        };
        let path = self.last_yard_path();
        let text = modops_document(&[yard.replacement()]);
        if let Err(error) = atomic_write(&path, text.as_bytes()) {
            eprintln!("warning: {}: {error}", path.display());
        }
    }

    /// `LOADOBJECT` (72105)
    pub(super) fn load_search_result_guid(&mut self, guid: &str) {
        let temp = self.quick_folder();
        match load_object(
            self.loaded.as_mut(),
            &self.resources,
            &temp,
            guid,
            EditorKind::Vehicle,
        ) {
            LoadTarget::Here(_) => drop(self.load_ship(guid.trim())),
            LoadTarget::Editor(kind) => self.request_editor(kind),
            LoadTarget::Nowhere => {}
        }
    }

    /// `IMPORTOBJECT` (49386)
    pub(super) fn import_object(&mut self) {
        if let Some(guid) = self.quick_load(&QuickRequest::import(5)).pop() {
            self.load_search_result_guid(&guid);
        }
    }

    /// `$BTRELOAD` (72197): open the editor again without the saved input.
    pub(super) fn reload(&mut self) {
        quick_files::clear(&self.quick_folder(), None);
        self.next_editor = Some(EditorKind::Vehicle);
        self.quit = true;
    }

    /// The folder of the quick files
    pub(super) fn quick_folder(&self) -> PathBuf {
        quick_files::temp_folder(&self.resources, self.quick_root_override.as_deref())
    }

    /// `DEFSAVE` (72056)
    pub(super) fn save_quick_state(&self) {
        if quick_files::enabled(&self.opts, self.quick_root_override.as_deref())
            && self.ship.is_some()
        {
            let icon = self.current_icon.as_deref();
            quick_files::save(&self.form, &self.quick_folder(), EditorKind::Vehicle, icon);
        }
    }

    /// `DEFLOAD` (72073)
    pub(super) fn load_quick_state(&mut self) {
        if !quick_files::enabled(&self.opts, self.quick_root_override.as_deref()) {
            return;
        }
        let Some(icon) =
            quick_files::restore(&self.form, &self.quick_folder(), EditorKind::Vehicle)
        else {
            return;
        };
        if !icon.is_empty() {
            self.current_icon = Some(icon);
        }
        self.trigger = crate::editors::trigger_panel::read(&self.form);
        crate::editors::trigger_panel::show(&self.form, &self.resources, &self.trigger);
        show_guid(&self.form, &self.guid());
        // The text number of a new object that was not saved yet.
        let description = self.form.text("$IGUID_D").trim().to_owned();
        if let Some(ship) = self.ship.as_mut()
            && !self.texts.contains(&description)
        {
            ship.own_texts.push(description);
        }
        self.draw_icon();
        form::show_costs(&self.form, &self.icons());
        form::show_can_be_attacked(&self.form);
        self.mark_auto_cargo();
        let _ = drain_events();
    }

    /// `$BTGETFRESHGUID` (73821): everything else stays. The new ship gets a
    /// description of its own, so the text of the source stays as it is.
    pub(super) fn new_object(&mut self, name: &str) {
        let guid = self.free_guid(&[]);
        let description = self.free_guid(&[&guid]);
        self.form.set_text("$INAME", name);
        show_guid(&self.form, &guid);
        self.form.set_text("$IGUID_D", &description);
        if let Some(ship) = self.ship.as_mut() {
            ship.own_texts.push(description);
        }
    }
}
