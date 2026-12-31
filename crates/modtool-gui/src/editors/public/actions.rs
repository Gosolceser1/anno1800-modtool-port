//! What the buttons do.

use super::*;

/// `CHECKINGREDIENTS` (66802)
const INFLUENCE_TYPES: [&str; 13] = [
    "None",
    "AirShip",
    "Guildhouse",
    "HarborOffice",
    "Townhall",
    "WarShip",
    "TradeShip",
    "MuseumModule",
    "ZooModule",
    "CharterRoutes",
    "DefenseBuilding",
    "WorkforceTransfer",
    "BotanicModule",
];
impl PublicApp {
    pub(super) fn source_guid(&self) -> Option<String> {
        self.building
            .as_ref()
            .map(|building| building.source_guid.clone())
    }

    /// `CONVERTREGION` (57765)
    pub(super) fn convert_region(&mut self) {
        let regions = self.regions();
        let region = regions.to_region_string();
        for slot in 0..2 {
            let [guid, amount] =
                ["GUID", "AMOUNT"].map(|field| format!("$IMAINTENANCE{field}{}", slot + 1));
            let old = (
                self.form.text(&guid).trim().to_owned(),
                self.form.text(&amount),
            );
            if let Some(building) = self.building.as_mut() {
                let (new, _) = (building.parked_workforce).convert(slot, old, &region);
                self.form.set_text(&guid, &new.0);
                self.form.set_text(&amount, &new.1);
            }
        }
        for number in 1..=6 {
            let hidden = format!("$IINGREDIENTGUID{number}");
            let new = match (self.form.text(&hidden).trim(), regions.africa) {
                ("114356", false) => "1010196",
                ("1010196", true) => "114356",
                ("114402", false) => "1010205",
                ("1010205", true) => "114402",
                _ => continue,
            };
            self.form.set_text(&hidden, new);
        }
        self.draw_pictures();
    }

    pub(super) fn pick_warehouse(&mut self, button: &str, hidden: &str) {
        if let Some(guid) = self.pick_one("_tPublicWarehouse;_tPublicMODs", 1) {
            let name = self.texts.text_for_id(&guid);
            self.form.set_text(button, &name);
            self.form.set_text(hidden, &guid);
            self.form.update_tip(button, &format!("{name} ({guid})"));
        }
    }

    pub(super) fn load_named(&mut self, hidden: &str) {
        let guid = self.form.text(hidden).trim().to_owned();
        if !guid.is_empty() {
            self.load_search_result_guid(&guid);
        }
    }

    pub(super) fn choose_influence_type(&mut self) {
        let chosen = self.picker_seam.picked.take().or_else(|| {
            self.tools()
                .choose(&Choice {
                    title: &translate(self.lang, "Influence Cost Type"),
                    subtitle: "",
                    entries: &INFLUENCE_TYPES.map(str::to_owned),
                    numsel: 1,
                    checkboxes: false,
                    size: (200, 500),
                    sort: false,
                    rows: Rows::Single,
                    pressed: false,
                })?
                .into_iter()
                .next()
        });
        if let Some(chosen) = chosen.filter(|chosen| !chosen.is_empty()) {
            let chosen = modtool_features::public::influence_cost_type_value(&chosen);
            self.form.set_text("$BTCHOOSEINFLUENCECOSTTYPE", chosen);
        }
    }

    pub(super) fn pick_object_id(&mut self) {
        let picked = self.picker_seam.picked.take();
        let picked = picked.or_else(|| self.tools().choose_from_cache("ID", "public_ids.cache"));
        if let Some(id) = picked {
            self.form.set_text("$BTOBJID", &id);
        }
    }

    pub(super) fn show_related_items(&mut self) {
        let guid = self.guid();
        if let Some(chosen) = self.related_object(&guid, Relation::Items) {
            self.load_search_result_guid(&chosen);
        }
    }

    /// `$BTPEEK` (66897)
    pub(super) fn peek_target_list(&mut self) {
        let rows = crate::editors::object_picks::traced_list_rows(&self.form, "$LTARGETLIST", 1);
        if rows.is_empty()
            || crate::editors::object_picks::capture_peek_rows(&mut self.picker_seam, &rows)
        {
            return;
        }
        crate::windows::effectlist_ui::show_contents(self.form.hwnd, &self.icons(), &rows);
    }

    /// `$BTGETFRESHGUID` (74243)
    pub(super) fn new_object(&mut self, name: &str) {
        let Some(loaded) = self.loaded.as_ref() else {
            return;
        };
        let guid = free_guid_with_extra(loaded, self.allocator.as_ref(), &[]);
        let used: Vec<u32> = guid.parse().into_iter().collect();
        let description = free_guid_with_extra(loaded, self.allocator.as_ref(), &used);
        self.form.set_text("$INAME", name);
        show_guid(&self.form, &guid);
        self.form.set_text("$IGUID_D", &description);
        if let Some(building) = self.building.as_mut() {
            building.own_texts.push(description);
        }
        set_rows_mode(&self.form, InsertMode::Before, self.lang);
    }

    /// `MODELVIEWER(…, 1)`: open or close the viewer for the GUID in `var`.
    pub(super) fn toggle_model_viewer(&self, var: &str) {
        let guid = self.form.text(var);
        crate::windows::model_viewer::toggle(self.lang, &self.resources, &self.texts, &guid, 6);
    }

    /// Tools menu `$M_DEFSETTINGS`: native `CREATEABOUTGUI` (F44, 65472–65743).
    pub(super) fn open_about_dialog(&mut self) {
        if crate::program::settings::configure(self.form.hwnd, self.lang, &self.resources) {
            self.quit = true;
            self.next_editor = None;
        }
    }

    /// `FILTERXML` (70818)
    pub(super) fn open_xml_search_dialog(&mut self) {
        match find_by_xml(self.form.hwnd, &self.icons()) {
            FilterXmlResult::OpenAsset(guid) => self.load_search_result_guid(&guid),
            FilterXmlResult::ImportObject => self.import_object(),
            FilterXmlResult::Cancelled => {}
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
            EditorKind::Public,
        ) {
            LoadTarget::Here(index) => drop(self.load_record(index)),
            LoadTarget::Editor(kind) => self.request_editor(kind),
            LoadTarget::Nowhere => {}
        }
    }

    pub(super) fn icon_path(&self, icon: &str) -> Option<String> {
        crate::editors::object_icon::resolve_icon_path(&self.resources, icon)
            .map(|file| file.to_string_lossy().into_owned())
    }

    /// `$CURRENTICON`: the chosen picture or the one of the loaded object.
    pub(super) fn current_icon_path(&self) -> Option<String> {
        self.current_icon.clone().or_else(|| {
            let icon = self.building.as_ref()?.icon.trim();
            if icon.is_empty() {
                return None;
            }
            self.icon_path(icon)
                .or_else(|| Some(icon.replace('/', "\\")))
        })
    }

    /// `GETITEMIMAGE` (43645)
    pub(super) fn open_icon_chooser_dialog(&mut self) {
        let current = self.current_icon_path();
        let chosen = crate::windows::icon_ui::choose_object_icon(
            self.form.hwnd,
            self.lang,
            &self.resources,
            current.as_deref(),
        );
        if let Some(icon) = chosen {
            self.icons().update_icon(
                &self.form,
                &icon,
                crate::editors::object_icon::DEFAULT_BACKDROP,
            );
            self.current_icon = Some(icon);
        }
    }

    /// The folder of the quick files
    pub(super) fn quick_folder(&self) -> PathBuf {
        quick_files::temp_folder(&self.resources, self.quick_root_override.as_deref())
    }

    /// `DEFSAVE` (72056)
    pub(super) fn save_quick_state(&mut self) {
        if quick_files::enabled(&self.opts, self.quick_root_override.as_deref()) {
            let icon = self.current_icon.as_deref();
            quick_files::save(&self.form, &self.quick_folder(), EditorKind::Public, icon);
        }
    }

    /// `DEFLOAD` (72073)
    pub(super) fn load_quick_state(&mut self) {
        if !quick_files::enabled(&self.opts, self.quick_root_override.as_deref()) {
            return;
        }
        let Some(icon) = quick_files::restore(&self.form, &self.quick_folder(), EditorKind::Public)
        else {
            return;
        };
        if !icon.is_empty() {
            self.current_icon = Some(icon);
        }
        self.trigger = crate::editors::trigger_panel::read(&self.form);
        self.resolver = RESOLVERS
            .into_iter()
            .find(|(var, _)| self.form.is_checked(var))
            .map(|(_, resolver)| resolver);
        let guid = self.guid();
        show_guid(&self.form, &guid);
        self.draw_pictures();
        crate::editors::trigger_panel::show(&self.form, &self.resources, &self.trigger);
        self.check_resolver();
        self.with_panel(|panel, host| panel.restored(host));
    }

    /// Close this window and open the same editor again.
    pub(super) fn reopen(&mut self) {
        self.save_quick_state();
        self.next_editor = Some(EditorKind::Public);
        self.quit = true;
    }

    /// Switch to another editor (the outer `run` loop creates its form).
    pub(super) fn request_editor(&mut self, editor: EditorKind) {
        // `CHECKGLOBALSWITCH` 52058 / `CHECKDEFBUTTONS` 72204–72240: DEFSAVE
        // before switching editors.
        self.save_quick_state();
        self.next_editor = Some(editor);
        self.quit = true;
    }

    /// `INFOBOX` (68268)
    pub(super) fn open_help(&self, chapter: &str) {
        crate::windows::help::show(chapter, self.lang, &self.resources);
    }

    /// `IMPORTOBJECT` (49386)
    pub(super) fn import_object(&mut self) {
        let request = QuickRequest::import(6);
        if let Some(guid) = self.quick_load(&request).pop() {
            self.load_search_result_guid(&guid);
        }
    }

    /// `$BTRELOAD` (72197): forget the quick files and open the editor again.
    pub(super) fn reload_current(&mut self) {
        quick_files::clear(&self.quick_folder(), None);
        self.next_editor = Some(EditorKind::Public);
        self.quit = true;
    }

    /// `$BTSWITCHLANG` (72187): ModTool starts again in the chosen language.
    pub(super) fn switch_language(&mut self) {
        let chosen = crate::program::language_ui::choose_language(
            self.form.hwnd,
            self.lang,
            &self.resources,
        );
        if let Some(lang) = chosen {
            self.lang = lang;
            self.next_editor = None;
            self.quit = true;
        }
    }

    /// Buttons that show a product (`CHECKINGREDIENTS`, 66801; 74256).
    pub(super) fn product_command(&mut self, var: &str) -> bool {
        let (tag, hidden, amount, default) = if let Some(number) = var.strip_prefix("$BTINGREDIENT")
        {
            (
                -3,
                format!("$IINGREDIENTGUID{number}"),
                format!("$IAMOUNT{number}"),
                "10",
            )
        } else if let Some(number) = var.strip_prefix("$BTMAINTENANCE") {
            let (tag, default) = if number == "1" {
                (-5, "25")
            } else {
                (-8, "250")
            };
            (
                tag,
                format!("$IMAINTENANCEGUID{number}"),
                format!("$IMAINTENANCEAMOUNT{number}"),
                default,
            )
        } else if var == "$BTOUTPUT" {
            (7, "$IOUTPUTGUID".to_owned(), String::new(), "")
        } else if var == "$BTOUTPUTPOWER" {
            (5, "$IOUTPUTPOWERGUID".to_owned(), String::new(), "")
        } else {
            return false;
        };
        let Some(guid) = self.pick_one("#_pProducts", tag) else {
            return true;
        };
        self.form.set_text(&hidden, guid.trim());
        if !amount.is_empty() && autoit_int(&self.form.text(&amount)) == 0 {
            self.form.set_text(&amount, default);
        }
        if var == "$BTOUTPUTPOWER"
            && let Some(icon) = self.icons().icon_name(&guid)
        {
            // 74265: the plant takes over the picture of the product.
            self.current_icon = Some(self.icon_path(&icon).unwrap_or(icon));
        }
        self.draw_pictures();
        true
    }
}
