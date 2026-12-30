//! Other objects: import, search, new object, quick files, language.

use super::*;

impl BuildingApp {
    /// `CREATEABOUTGUI` (65472)
    pub(super) fn open_about_dialog(&mut self) {
        if crate::program::settings::configure(self.form.hwnd, self.lang, &self.resources) {
            self.quit = true;
            self.next_editor = None;
        }
        self.form
            .set_enabled_var("$MAINFACTORYCHECK", !self.handles_main_factory());
    }

    /// `FILTERXML` (70818)
    pub(super) fn open_xml_search_dialog(&mut self) {
        match find_by_xml(self.form.hwnd, &self.icons()) {
            FilterXmlResult::OpenAsset(guid) => self.load_search_result_guid(&guid),
            FilterXmlResult::ImportObject => self.import_object(),
            FilterXmlResult::Cancelled => {}
        }
    }

    pub(super) fn show_related_items(&mut self) {
        let guid = self.form.text("$IGUID");
        if let Some(chosen) = self.related_object(&guid, Relation::Items) {
            self.load_search_result_guid(&chosen);
        }
    }

    /// `LOADOBJECT` (72105)
    pub(super) fn load_search_result_guid(&mut self, guid: &str) {
        let current = self.editor_kind();
        let temp = self.quick_folder();
        match load_object(self.loaded.as_mut(), &self.resources, &temp, guid, current) {
            LoadTarget::Here(index) => self.load_record(index, false),
            LoadTarget::Editor(kind) => self.request_editor(kind),
            LoadTarget::Nowhere => {}
        }
    }

    /// `IMPORTOBJECT` (49386)
    pub(super) fn import_object(&mut self) {
        let request = QuickRequest::import(self.appmode());
        if let Some(guid) = self.quick_load(&request).pop() {
            self.load_search_result_guid(&guid);
        }
    }

    /// `$BTPEEK` (66897): what the chosen target lists contain.
    pub(super) fn peek_target_list(&mut self) {
        let rows = crate::editors::object_picks::traced_list_rows(&self.form, "$LTARGETLIST", 1);
        if rows.is_empty()
            || crate::editors::object_picks::capture_peek_rows(&mut self.picker_seam, &rows)
        {
            return;
        }
        crate::windows::effectlist_ui::show_contents(self.form.hwnd, &self.icons(), &rows);
    }

    /// The editor buttons and F1 to F6: the open editor stays as it is
    /// (`CHECKDEFBUTTONS` 72202-72251, `CHECKGLOBALSWITCH` 52058).
    pub(super) fn switch_editor(&mut self, editor: EditorKind) {
        if editor != self.editor_kind() {
            self.request_editor(editor);
        }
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
        quick_files::clear(&self.quick_folder(), None);
        self.next_editor = Some(self.editor_kind());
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
            self.save_quick_state();
            self.lang = lang;
            self.next_editor = None;
            self.quit = true;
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
            quick_files::save(&self.form, &self.quick_folder(), self.editor_kind(), icon);
        }
    }

    /// `DEFLOAD` (72073)
    pub(super) fn load_quick_state(&mut self) {
        if !quick_files::enabled(&self.opts, self.quick_root_override.as_deref()) {
            return;
        }
        let Some(icon) = quick_files::restore(&self.form, &self.quick_folder(), self.editor_kind())
        else {
            return;
        };
        if !icon.is_empty() {
            self.current_icon = Some(icon);
        }
        self.read_form();
        self.with_panel(|panel, host| panel.restored(host));
        self.sync_form_from_model();
    }
}
