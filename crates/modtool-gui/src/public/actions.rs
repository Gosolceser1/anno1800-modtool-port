//! What the buttons do.

use super::*;

/// `$ARRWF_*` (38948-38951).
const WORKFORCE_MODERATE: [&str; 6] = [
    "1010052", "1010115", "1010116", "1010117", "1010128", "124478",
];
const WORKFORCE_COLONY01: [&str; 2] = ["1010366", "1010367"];
const WORKFORCE_ARCTIC: [&str; 2] = ["112653", "112654"];
const WORKFORCE_AFRICA: [&str; 2] = ["114340", "114341"];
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
/// `_lWorkforce/xml.list` GUIDs (`FOLDERTOARRAY` 57722-57731).
fn workforce_guids(editor_files: Option<&Path>) -> Vec<String> {
    let mut guids = Vec::new();
    if let Some(editor_files) = editor_files
        && let Ok(contents) = fs::read_to_string(editor_files.join("_lWorkforce").join("xml.list"))
    {
        for line in contents.lines() {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            if let Some((guid, _)) = parse_list_file_name(line) {
                guids.push(guid);
            }
        }
    }
    if guids.is_empty() {
        for list in [
            &WORKFORCE_MODERATE[..],
            &WORKFORCE_COLONY01[..],
            &WORKFORCE_ARCTIC[..],
            &WORKFORCE_AFRICA[..],
        ] {
            guids.extend(list.iter().map(|guid| (*guid).to_owned()));
        }
    }
    guids
}

/// `CONVERTGUID` 57732-57764: convert a workforce maintenance product to
/// the first product of the selected region, or `None` (clear) for
/// multi-region selections.
fn convert_guid_for_region(guid: &str, region: &str, workforce: &[String]) -> Option<String> {
    if !workforce.iter().any(|entry| entry == guid) {
        return Some(guid.to_owned());
    }
    if region.contains(';') {
        return None;
    }
    let list: &[&str] = match region {
        "Moderate" => &WORKFORCE_MODERATE,
        "Colony01" => &WORKFORCE_COLONY01,
        "Arctic" => &WORKFORCE_ARCTIC,
        "Africa" => &WORKFORCE_AFRICA,
        _ => return Some(guid.to_owned()),
    };
    if list.contains(&guid) {
        Some(guid.to_owned())
    } else {
        Some(list[0].to_owned())
    }
}

impl PublicApp {
    pub(super) fn source_guid(&self) -> Option<String> {
        self.building
            .as_ref()
            .map(|building| building.source_guid.clone())
    }

    /// `CONVERTREGION` (57765)
    pub(super) fn convert_region(&mut self) {
        let workforce = workforce_guids(self.resources.editor_files.as_deref());
        let regions = self.regions();
        let region = regions.to_region_string();
        for number in 1..=2 {
            let hidden = format!("$IMAINTENANCEGUID{number}");
            match convert_guid_for_region(self.form.text(&hidden).trim(), &region, &workforce) {
                Some(guid) if !guid.is_empty() => self.form.set_text(&hidden, &guid),
                _ => {
                    self.form.set_text(&hidden, "");
                    self.form
                        .set_text(&format!("$IMAINTENANCEAMOUNT{number}"), "");
                }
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
                    checkboxes: 0,
                    width: 200,
                    height: 500,
                    sort: false,
                    regions: false,
                })?
                .into_iter()
                .next()
        });
        if let Some(chosen) = chosen.filter(|chosen| !chosen.is_empty()) {
            self.form.set_text("$BTCHOOSEINFLUENCECOSTTYPE", &chosen);
        }
    }

    pub(super) fn pick_object_id(&mut self) {
        let title = translate(self.lang, "Choose");
        if let Some(id) = pick_id_cache(
            &mut self.picker_seam,
            self.form.hwnd,
            self.lang,
            &self.resources,
            &self.texts,
            "ID",
            &title,
            "public_ids.cache",
            400,
            300,
        ) {
            self.form.set_text("$BTOBJID", &id);
        }
    }

    pub(super) fn show_related_items(&mut self) {
        let guid = self.guid();
        let Some(loaded) = self.loaded.as_ref() else {
            return;
        };
        if let Some(chosen) = crate::related::choose(
            &mut self.picker_seam,
            self.form.hwnd,
            self.lang,
            &self.resources,
            loaded,
            &self.texts,
            &guid,
            crate::related::Relation::Items,
        ) {
            self.load_search_result_guid(&chosen);
        }
    }

    /// `$BTPEEK` (66897)
    pub(super) fn peek_target_list(&mut self) {
        let rows = crate::app::traced_list_rows(&self.form, "$LTARGETLIST", 1);
        if rows.is_empty() || crate::app::capture_peek_rows(&mut self.picker_seam, &rows) {
            return;
        }
        crate::effectlist_ui::peek_list_rows(
            self.form.hwnd,
            self.lang,
            &self.resources,
            &self.texts,
            &rows,
            self.resources.editor_files.as_deref(),
        );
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

    pub(super) fn toggle_model_viewer(&mut self) {
        if let Some(mut viewer) = self.model_viewer.take() {
            viewer.close();
            self.form.set_image(
                "$BTMODELVIEW",
                &self.resources,
                model_viewer_button_image(false),
            );
            return;
        }
        let guid = self.form.text("$IMODELGUID");
        let mut options =
            ModelViewerOptions::for_model_guid(self.lang, guid.trim()).with_parent(self.form.hwnd);
        if let Some(dir) = self.resources.modtool_dir.clone() {
            options = options.with_app_dir(dir);
        }
        match open_model_viewer(&self.resources, &options) {
            Ok(Some(viewer)) => {
                self.form
                    .set_image("$BTMODELVIEW", &self.resources, viewer.button_image());
                self.model_viewer = Some(viewer);
            }
            Ok(None) => {}
            Err(error) => self.warn(&format!("Could not open the model viewer: {error}")),
        }
    }

    /// Tools menu `$M_DEFSETTINGS`: native `CREATEABOUTGUI` (F44, 65472–65743).
    pub(super) fn open_about_dialog(&mut self) {
        let app_dir = crate::settings_ui::settings_app_root(&self.resources);
        let options = crate::settings_ui::AboutOptions::new(
            self.form.hwnd,
            self.lang,
            &self.resources,
            &app_dir,
        );
        match crate::settings_ui::open_about(options) {
            Ok(outcome) => {
                let hwnd = self.form.hwnd;
                if apply_about_outcome(&self.resources, &outcome, |notice| {
                    message_box(hwnd, notice, APP_TITLE, 0x30);
                }) {
                    self.quit = true;
                    self.next_editor = None;
                }
            }
            Err(error) => {
                message_box(
                    self.form.hwnd,
                    &format!("Could not open the configuration: {error}"),
                    APP_TITLE,
                    0x30,
                );
            }
        }
    }

    /// Tools menu `$DEFXMLSEARCH` / F8: native `FILTERXML` (F54, 70818–71286).
    /// Preset files are writable copies under `<settings-app-root>/filterxml/`
    /// seeded from the shipped `res/filter_all.txt` / `filter_all.Backup`.
    pub(super) fn open_xml_search_dialog(&mut self) {
        let dir = self.tools().tool_sandbox_root().join("filterxml");
        let presets = dir.join("filter_all.txt");
        let backup = dir.join("filter_all.Backup");
        let result = {
            let options = crate::search_ui::FilterXmlOptions::new(
                &presets,
                &backup,
                self.loaded.as_ref(),
                &self.texts,
            );
            crate::search_ui::filter_xml(self.form.hwnd, self.lang, &self.resources, &options)
        };
        match result {
            crate::search_ui::FilterXmlResult::OpenAsset(guid) => {
                self.load_search_result_guid(&guid);
            }
            crate::search_ui::FilterXmlResult::ImportObject => {
                self.import_object();
            }
            crate::search_ui::FilterXmlResult::Cancelled => {}
        }
    }

    /// `LOADOBJECT` (72105)
    pub(super) fn load_search_result_guid(&mut self, guid: &str) {
        let workspace = self.quick_workspace();
        match load_object(
            self.loaded.as_mut(),
            &self.resources,
            &workspace,
            guid,
            EditorKind::Public,
        ) {
            LoadTarget::Here(index) => drop(self.load_record(index)),
            LoadTarget::Editor(kind) => self.request_editor(kind),
            LoadTarget::Nowhere => {}
        }
    }

    pub(super) fn icon_path(&self, icon: &str) -> Option<String> {
        crate::iteminfo_ui::resolve_icon_path(&self.resources, icon)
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

    /// `$BTICON`: `GETITEMIMAGE` + `UPDATEICON` (43645–43665, 43721–43740,
    /// 71755–71756 / 71975–71976 / 72471–72472 / 73442–73443 / 73739–73740 /
    /// 74242–74243). Converted icons go to the writable
    /// `<settings-app-root>/modgraphics` sandbox (deviation: the shipped
    /// `ModTool_5.5/ModTool/modgraphics` is never written).
    pub(super) fn open_icon_chooser_dialog(&mut self) {
        let chosen = {
            let modgraphics = self.tools().tool_sandbox_root().join("modgraphics");
            let current = self.current_icon_path();
            let options = crate::icon_ui::IconChooserOptions {
                current_icon: current.as_deref(),
                ctrl_pressed: unsafe {
                    (windows_sys::Win32::UI::Input::KeyboardAndMouse::GetKeyState(
                        windows_sys::Win32::UI::Input::KeyboardAndMouse::VK_CONTROL as i32,
                    ) as i16)
                        < 0
                },
                modgraphics_dir: Some(modgraphics.as_path()),
                pick_file: None,
                background: None,
            };
            crate::icon_ui::get_item_image(self.form.hwnd, self.lang, &self.resources, &options)
        };
        if let Some(path) = chosen {
            let icon = path.replace('/', "\\");
            self.current_icon = Some(icon.clone());
            self.icons()
                .update_icon(&self.form, &icon, "back_factory.bmp");
        }
    }

    pub(super) fn quick_workspace(&self) -> crate::quicksave::QuickSaveWorkspace {
        crate::app::quick_workspace(&self.resources, self.quick_root_override.as_deref())
    }

    /// Quick-save wiring is active for interactive launches and for tests that
    /// inject a workspace root; evidence runs keep the shared sandbox clean.
    pub(super) fn quick_wiring_enabled(&self) -> bool {
        self.quick_root_override.is_some()
            || (self.opts.auto_close_ms.is_none()
                && !self.opts.exit_after_bind
                && self.opts.dump_report.is_none()
                && self.opts.auto_save.is_none()
                && !self.opts.no_load)
    }

    /// `DEFSAVE` (72056)
    pub(super) fn save_quick_state(&mut self) {
        if !self.quick_wiring_enabled() {
            return;
        }
        let workspace = self.quick_workspace();
        let icon = self.current_icon.clone().unwrap_or_default();
        let kind = crate::quicksave::QuickSaveKind::Public;
        if let Err(error) = save_form_quick_compat(&self.form, &workspace, kind, icon) {
            eprintln!("warning: DEFSAVE: {error}");
        }
    }

    /// `DEFLOAD` (72073)
    pub(super) fn load_quick_state(&mut self) {
        if !self.quick_wiring_enabled() {
            return;
        }
        let workspace = self.quick_workspace();
        let kind = crate::quicksave::QuickSaveKind::Public;
        let Some(report) = restore_quick(&self.form, &workspace, kind) else {
            return;
        };
        if let Some(icon) = report.current_icon.filter(|icon| !icon.trim().is_empty()) {
            self.current_icon = Some(icon);
        }
        self.trigger = crate::trigger_panel::read(&self.form);
        self.resolver = RESOLVERS
            .into_iter()
            .find(|(var, _)| self.form.is_checked(var))
            .map(|(_, resolver)| resolver);
        let guid = self.guid();
        show_guid(&self.form, &guid);
        self.draw_pictures();
        crate::trigger_panel::show(&self.form, &self.resources, &self.trigger);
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
        crate::help::show(chapter, self.lang, &self.resources);
    }

    /// `IMPORTOBJECT()` (49386–49394): blocking native `QUICKLOAD("", "*", 2,
    /// 0, $PARENT)` → `LOADOBJECT($RES)`.
    pub(super) fn import_object(&mut self) {
        let outcome = pick_import_object_seam(
            &mut self.picker_seam,
            self.form.hwnd,
            self.lang,
            &self.resources,
            self.loaded.as_ref(),
            &self.texts,
            1,
        );
        match outcome {
            Ok(Some(text)) => {
                if let Some(guid) = parse_import_guid(&text) {
                    self.load_search_result_guid(&guid);
                }
            }
            Ok(None) => {}
            Err(error) => {
                message_box(
                    self.form.hwnd,
                    &format!("Import object (IMPORTOBJECT) failed: {error}"),
                    APP_TITLE,
                    0x30,
                );
            }
        }
    }

    /// `$BTRELOAD` (72197): forget the quick files and load the object again.
    pub(super) fn reload_current(&mut self) {
        clear_quick_sandbox(&self.resources);
        let record = self
            .source_guid()
            .and_then(|guid| self.loaded.as_ref()?.find_object(&guid));
        if let Some(record) = record {
            self.load_record(record);
        }
    }

    /// `$BTSWITCHLANG` (72187): ModTool starts again in the chosen language.
    pub(super) fn switch_language(&mut self) {
        let chosen =
            crate::language_ui::choose_language(self.form.hwnd, self.lang, &self.resources);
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
