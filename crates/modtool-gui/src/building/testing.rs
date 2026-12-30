//! Access for the tests.

use super::*;

impl BuildingApp {
    pub fn test_form(&self) -> &NativeForm {
        &self.form
    }

    pub fn test_finder_catalog(&self) -> FinderCatalog {
        self.tools().finder_catalog()
    }

    pub fn test_load_finder_result(&mut self, guid: &str) {
        self.load_search_result_guid(guid);
    }

    pub fn test_model(&self) -> Option<&BuildingModel> {
        self.model.as_ref()
    }

    pub fn test_click(&mut self, var: &str) {
        if self.with_panel(|panel, host| panel.command(var, 0, host)) {
            self.read_form();
        } else if !self.trigger_command(var, 0) {
            self.click(var);
        }
    }

    pub fn test_set_picker_result(&mut self, guid: &str) {
        self.picker_seam.picked = Some(guid.to_owned());
    }

    pub fn test_select_participant(&mut self, index: usize) {
        self.form.combo_select("$CBPARTICIPANTS", index);
        self.handle_combo("$CBPARTICIPANTS");
    }

    pub fn test_model_viewer(&self) -> Option<&ModelViewer> {
        self.model_viewer.as_ref()
    }

    pub fn test_set_import_result(&mut self, outcome: Option<&str>) {
        self.picker_seam.import = Some(Ok(outcome.map(str::to_owned)));
    }

    pub fn test_set_import_error(&mut self, error: &str) {
        self.picker_seam.import = Some(Err(error.to_owned()));
    }

    pub fn test_capture_peek(&mut self) {
        self.picker_seam.peek_capture = Some(Vec::new());
    }

    pub fn test_peek_rows(&self) -> Option<Vec<String>> {
        self.picker_seam.peek_capture.clone()
    }

    pub fn test_set_quick_root(&mut self, root: &Path) {
        self.quick_root_override = Some(root.to_path_buf());
    }

    pub fn test_set_export_root(&mut self, root: &Path) {
        self.export_root_override = Some(root.to_path_buf());
    }

    pub fn test_set_current_icon(&mut self, icon: &str) {
        self.current_icon = Some(icon.to_owned());
    }

    pub fn test_quick_load(&mut self) {
        self.load_quick_state();
    }

    pub fn test_quick_save(&mut self) {
        self.save_quick_state();
    }

    pub fn test_key(&mut self, vk: u32, ctrl: bool) {
        self.handle_key(vk, ctrl);
    }
}
