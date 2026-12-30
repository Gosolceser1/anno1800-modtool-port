//! Access for the tests.

use super::*;

impl PublicApp {
    pub fn test_form(&self) -> &NativeForm {
        &self.form
    }

    pub fn test_model(&self) -> Option<PublicModel> {
        self.read_form()
    }

    pub fn test_report(&self) -> String {
        self.build_report()
    }

    pub fn test_bind_guid(&mut self, guid: &str) -> bool {
        self.loaded
            .as_ref()
            .and_then(|loaded| loaded.find_object(guid))
            .is_some_and(|record| self.load_record(record))
    }

    /// Choose an entry of a list or type a text.
    pub fn test_click(&mut self, var: &'static str) {
        if !self.with_panel(|panel, host| panel.command(var, 0, host)) {
            self.handle_command(var, 0);
        }
    }

    pub fn test_right_click(&mut self, var: &str) {
        if let Some(target) = self.form.hwnd_by_var(var) {
            self.right_click(target as isize);
        }
    }

    pub fn test_yard_menu(&mut self, var: &str) {
        self.yard_command(var);
    }

    pub fn test_clone(&mut self, name: &str) {
        self.new_object(name);
    }

    /// Save only the ModOps file.
    pub fn test_export_to(&mut self, path: &Path) -> Option<String> {
        let previous = self.opts.auto_save.replace(path.to_path_buf());
        self.export();
        self.opts.auto_save = previous;
        self.export_status.clone()
    }

    pub fn test_finder_catalog(&self) -> FinderCatalog {
        self.tools().finder_catalog()
    }

    pub fn test_load_finder_result(&mut self, guid: &str) {
        self.load_search_result_guid(guid);
    }

    pub fn test_set_picker_result(&mut self, guid: &str) {
        self.picker_seam.picked = Some(guid.to_owned());
    }

    pub fn test_model_viewer(&self) -> Option<&ModelViewer> {
        self.model_viewer.as_ref()
    }

    pub fn test_set_import_result(&mut self, outcome: Option<&str>) {
        self.picker_seam.import = Some(Ok(outcome.map(str::to_owned)));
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

    pub fn test_quick_load(&mut self) {
        self.load_quick_state();
    }

    pub fn test_quick_save(&mut self) {
        self.save_quick_state();
    }

    pub fn test_key(&mut self, vk: u32, ctrl: bool) {
        self.handle_key(vk, ctrl);
    }

    pub fn test_last_create_request(&self) -> Option<&crate::createmod_ui::CreateModRequest> {
        self.last_create_request.as_ref()
    }

    pub fn test_set_export_root(&mut self, root: &Path) {
        self.export_root_override = Some(root.to_path_buf());
    }

    pub fn test_set_current_icon(&mut self, path: &str) {
        self.current_icon = Some(path.to_owned());
    }
}
