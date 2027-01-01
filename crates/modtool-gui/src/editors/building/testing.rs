//! Access for the tests.

use super::*;

impl BuildingApp {
    /// Handle an event as if it came from the window.
    pub fn test_event(&mut self, event: UiEvent) {
        self.dispatch(event);
    }

    pub fn test_form(&self) -> &NativeForm {
        &self.form
    }

    pub fn test_load_finder_result(&mut self, guid: &str) {
        self.load_search_result_guid(guid);
    }

    /// Save only the ModOps file.
    pub fn test_export_to(&mut self, path: &Path) -> Option<String> {
        self.opts.auto_save = Some(path.to_path_buf());
        self.export();
        self.opts.auto_save = None;
        fs::read_to_string(path).ok()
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

    /// The live portrait of the participant.
    #[cfg(test)]
    pub(crate) fn test_live(
        &self,
    ) -> std::cell::RefMut<'_, crate::editors::live_portrait::LivePortrait> {
        self.live.borrow_mut()
    }

    /// What the editor's loop does for the live portrait each time round.
    pub fn test_tick_portrait(&self) {
        self.tick_portrait();
    }

    pub fn test_select_participant(&mut self, index: usize) {
        self.form.combo_select("$CBPARTICIPANTS", index);
        self.handle_combo("$CBPARTICIPANTS");
    }

    pub fn test_set_import_result(&mut self, outcome: Option<&str>) {
        self.picker_seam.picked = Some(outcome.unwrap_or_default().to_owned());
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
