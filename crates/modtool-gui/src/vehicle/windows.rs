//! Model viewer, icon chooser, search and settings of the editor.

use super::*;

impl VehicleApp {
    /// `MODELVIEWER(…, 1)`: open or close the viewer for the object in `var`.
    pub(super) fn toggle_model_viewer(&self, var: &str) {
        let guid = self.form.text(var);
        crate::model_viewer::toggle(self.lang, &self.resources, &self.texts, &guid, 5);
    }

    /// `CREATEABOUTGUI` (65472)
    pub(super) fn open_about_dialog(&mut self) {
        let hwnd = self.form.hwnd;
        let app_dir = crate::settings_ui::settings_app_root(&self.resources);
        let options =
            crate::settings_ui::AboutOptions::new(hwnd, self.lang, &self.resources, &app_dir);
        match crate::settings_ui::open_about(options) {
            Ok(outcome) => {
                if apply_about_outcome(&self.resources, &outcome, |notice| self.warn(notice)) {
                    self.quit = true;
                    self.next_editor = None;
                }
            }
            Err(error) => self.warn(&format!("Could not open the configuration: {error}")),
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
        let modgraphics = self.tools().tool_sandbox_root().join("modgraphics");
        let options = crate::icon_ui::IconChooserOptions {
            current_icon: self.current_icon.as_deref(),
            ctrl_pressed: control_pressed(),
            modgraphics_dir: Some(modgraphics.as_path()),
            pick_file: None,
            background: None,
        };
        let chosen =
            crate::icon_ui::get_item_image(self.form.hwnd, self.lang, &self.resources, &options);
        if let Some(path) = chosen {
            self.current_icon = Some(path.replace('/', "\\"));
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
        crate::help::show(chapter, self.lang, &self.resources);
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
}
