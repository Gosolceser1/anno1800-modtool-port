//! Other objects: import, search, new object, quick files, language.

use super::*;

impl BuildingApp {
    /// `CREATEABOUTGUI` (65472)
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
                let restart = crate::app::apply_about_outcome(&self.resources, &outcome, |text| {
                    self.warn(text);
                });
                if restart {
                    self.quit = true;
                    self.next_editor = None;
                }
            }
            Err(error) => self.warn(&error.to_string()),
        }
    }

    /// `FILTERXML` (70818)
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
            crate::search_ui::FilterXmlResult::ImportObject => self.import_object(),
            crate::search_ui::FilterXmlResult::Cancelled => {}
        }
    }

    pub(super) fn show_related_items(&mut self) {
        let guid = self.form.text("$IGUID");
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

    /// `LOADOBJECT` (72105)
    pub(super) fn load_search_result_guid(&mut self, guid: &str) {
        let current = self.editor_kind();
        let workspace = self.quick_workspace();
        match load_object(
            self.loaded.as_mut(),
            &self.resources,
            &workspace,
            guid,
            current,
        ) {
            LoadTarget::Here(index) => self.load_record(index, false),
            LoadTarget::Editor(kind) => self.request_editor(kind),
            LoadTarget::Nowhere => {}
        }
    }

    /// `IMPORTOBJECT` (49386)
    pub(super) fn import_object(&mut self) {
        let appmode = self.appmode();
        let outcome = crate::object_picks::pick_import_object_seam(
            &mut self.picker_seam,
            self.form.hwnd,
            self.lang,
            &self.resources,
            self.loaded.as_ref(),
            &self.texts,
            appmode,
        );
        match outcome {
            Ok(text) => {
                if let Some(guid) =
                    text.and_then(|text| crate::object_picks::parse_import_guid(&text))
                {
                    self.load_search_result_guid(&guid);
                }
            }
            Err(error) => self.warn(&error),
        }
    }

    /// `$BTPEEK` (66897): what the chosen target lists contain.
    pub(super) fn peek_target_list(&mut self) {
        let rows = crate::object_picks::traced_list_rows(&self.form, "$LTARGETLIST", 1);
        if rows.is_empty() || crate::object_picks::capture_peek_rows(&mut self.picker_seam, &rows) {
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

    /// Open another editor, or this one again.
    pub(super) fn request_editor(&mut self, editor: EditorKind) {
        self.save_quick_state();
        self.next_editor = Some(editor);
        self.quit = true;
    }

    /// 71950 / 72446: a copy with a new GUID and, in the Factory editor, a new
    /// production chain.
    pub(super) fn new_object(&mut self) {
        let name = ask_value(
            &mut self.picker_seam,
            self.form.hwnd,
            self.lang,
            &self.resources,
            &translate(self.lang, "New object:"),
            &self.form.text("$INAME"),
            false,
        );
        let (Some(name), Some(guid)) = (name, self.free_guid(&[])) else {
            return;
        };
        self.form.set_text("$INAME", &name);
        show_guid(&self.form, &guid);
        if self.is_factory() {
            self.form.set_checked("$MAINFACTORYCHECK", false);
            if let Some(chain) = self.free_guid(&[&guid]) {
                self.show_chain_guid(&chain);
            }
        }
        set_rows_mode(&self.form, InsertMode::Before, self.lang);
        if let Some(model) = self.model.as_mut() {
            model.cloned = true;
        }
    }

    /// `$BTRELOAD` (72197): forget the quick files and open the editor again.
    pub(super) fn reload(&mut self) {
        clear_quick_sandbox(&self.resources);
        self.next_editor = Some(self.editor_kind());
        self.quit = true;
    }

    /// `$BTSWITCHLANG` (72187): ModTool starts again in the chosen language.
    pub(super) fn switch_language(&mut self) {
        let chosen =
            crate::language_ui::choose_language(self.form.hwnd, self.lang, &self.resources);
        if let Some(lang) = chosen {
            self.save_quick_state();
            self.lang = lang;
            self.next_editor = None;
            self.quit = true;
        }
    }

    pub(super) fn quick_workspace(&self) -> crate::quicksave::QuickSaveWorkspace {
        crate::quick_files::quick_workspace(&self.resources, self.quick_root_override.as_deref())
    }

    /// Not for runs that only write a report or an export.
    pub(super) fn quick_wiring_enabled(&self) -> bool {
        self.quick_root_override.is_some()
            || (self.opts.auto_close_ms.is_none()
                && !self.opts.exit_after_bind
                && self.opts.dump_report.is_none()
                && self.opts.auto_save.is_none()
                && !self.opts.no_load)
    }

    pub(super) fn quick_kind(&self) -> crate::quicksave::QuickSaveKind {
        match self.kind {
            BuildingKind::Farm => crate::quicksave::QuickSaveKind::Farm,
            BuildingKind::Factory => crate::quicksave::QuickSaveKind::Factory,
        }
    }

    /// `DEFSAVE` (72056)
    pub(super) fn save_quick_state(&mut self) {
        if !self.quick_wiring_enabled() {
            return;
        }
        let workspace = self.quick_workspace();
        let icon = self.current_icon.clone().unwrap_or_default();
        if let Err(error) = crate::quick_files::save_form_quick_compat(
            &self.form,
            &workspace,
            self.quick_kind(),
            icon,
        ) {
            eprintln!("warning: DEFSAVE failed: {error}");
        }
    }

    /// `DEFLOAD` (72073)
    pub(super) fn load_quick_state(&mut self) {
        if !self.quick_wiring_enabled() {
            return;
        }
        let workspace = self.quick_workspace();
        let Some(report) =
            crate::quick_files::restore_quick(&self.form, &workspace, self.quick_kind())
        else {
            return;
        };
        if let Some(icon) = report.current_icon.filter(|icon| !icon.trim().is_empty()) {
            self.current_icon = Some(icon);
        }
        self.read_form();
        self.with_panel(|panel, host| panel.restored(host));
        self.sync_form_from_model();
    }
}
