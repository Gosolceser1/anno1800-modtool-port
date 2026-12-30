//! Model viewer, icon chooser, search and settings of the editor.

use super::*;

impl VehicleApp {
    /// `MODELVIEWER(…, 1)`: open or close the viewer for the object in `var`.
    pub(super) fn toggle_model_viewer(&self, var: &str) {
        let guid = self.form.text(var);
        crate::windows::model_viewer::toggle(self.lang, &self.resources, &self.texts, &guid, 5);
    }

    /// `CREATEABOUTGUI` (65472)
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

    /// `$BTICON`: `GETITEMIMAGE` (43645). Converted pictures go to
    /// `modgraphics`.
    pub(super) fn open_icon_chooser_dialog(&mut self) {
        let current = self.current_icon.clone();
        let chosen = crate::windows::icon_ui::choose_object_icon(
            self.form.hwnd,
            self.lang,
            &self.resources,
            current.as_deref(),
        );
        if let Some(icon) = chosen {
            self.current_icon = Some(icon);
            self.draw_icon();
        }
    }

    /// Open another editor, or this one again, with the input kept
    /// (`CHECKDEFBUTTONS` 72204).
    pub(super) fn request_editor(&mut self, editor: EditorKind) {
        self.save_quick_state();
        self.next_editor = Some(editor);
        self.quit = true;
    }

    /// `INFOBOX` (68268)
    pub(super) fn open_help(&self, chapter: &str) {
        crate::windows::help::show(chapter, self.lang, &self.resources);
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
}
