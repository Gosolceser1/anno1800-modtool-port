//! Access for the tests.

use super::*;

impl VehicleApp {
    /// Handle an event as if it came from the window.
    pub fn test_event(&mut self, event: UiEvent) {
        self.dispatch(event);
    }

    pub fn test_form(&self) -> &NativeForm {
        &self.form
    }

    /// The ship as the controls show it.
    pub fn test_ship(&self) -> Option<Ship> {
        let loaded = &self.ship.as_ref()?.ship;
        Some(form::read(&self.form, loaded, &self.projectiles))
    }

    pub fn test_trigger(&self) -> &TriggerState {
        &self.trigger
    }

    /// The projectile choices of the combo, without `"---"`.
    pub fn test_projectiles(&self) -> &[(String, String)] {
        &self.projectiles
    }

    pub fn test_export_status(&self) -> Option<&str> {
        self.export_status.as_deref()
    }

    /// Write `value` into a field as if the user typed it.
    pub fn test_edit_text(&mut self, var: &'static str, value: &str) {
        self.form.set_text(var, value);
        self.handle_command(var, 0x0300);
    }

    pub fn test_click(&mut self, var: &'static str) {
        self.handle_command(var, 0);
    }

    pub fn test_set_checked(&mut self, var: &'static str, checked: bool) {
        self.form.set_checked(var, checked);
        self.handle_command(var, 0);
    }

    pub fn test_right_click(&mut self, var: &str) {
        if let Some(hwnd) = self.form.hwnd_by_var(var) {
            self.right_click(hwnd as isize);
        }
    }

    pub fn test_clone(&mut self, name: &str) {
        self.new_object(name);
    }

    pub fn test_key(&mut self, vk: u32, ctrl: bool) {
        self.handle_key(vk, ctrl);
    }

    pub fn test_export_to(&mut self, path: &Path) -> Option<String> {
        self.opts.auto_save = Some(path.to_path_buf());
        self.export();
        self.opts.auto_save = None;
        fs::read_to_string(path).ok()
    }

    pub fn test_load_finder_result(&mut self, guid: &str) {
        self.load_search_result_guid(guid);
    }

    pub fn test_set_picker_result(&mut self, guid: &str) {
        self.picker_seam.picked = Some(guid.to_owned());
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

    pub fn test_quick_save(&self) {
        self.save_quick_state();
    }

    pub fn test_next_editor(&self) -> Option<EditorKind> {
        self.next_editor
    }

    pub fn test_last_create_request(
        &self,
    ) -> Option<&crate::windows::createmod_ui::CreateModRequest> {
        self.last_create_request.as_ref()
    }
}
