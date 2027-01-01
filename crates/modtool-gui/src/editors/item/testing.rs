//! Access for the tests.

use super::*;

impl ItemApp {
    /// Handle an event as if it came from the window.
    pub fn test_event(&mut self, event: UiEvent) {
        self.dispatch(event);
    }

    pub fn test_form(&self) -> &NativeForm {
        &self.form
    }

    pub fn test_model(&self) -> Option<ItemModel> {
        self.read_form()
    }

    /// Show the item again after `change`, as if it was loaded like this.
    pub fn test_reload_with(&mut self, change: impl FnOnce(&mut ItemModel)) {
        let item = self.item.as_ref().expect("item");
        let (xml, mut model) = (item.asset_xml.clone(), item.loaded.clone());
        change(&mut model);
        self.show_item(xml, model);
    }

    /// The item as it was loaded.
    pub fn test_loaded_model(&self) -> Option<ItemModel> {
        let mut model = self.item.as_ref()?.loaded.clone();
        model.standard.info_description = Some(self.form.text("$IGUID_D"));
        Some(model)
    }

    /// The field is left with another text.
    pub fn test_leave(&mut self, var: &'static str) {
        self.handle_command(var, 0x0200);
    }

    pub fn test_trigger(&self) -> &TriggerState {
        &self.trigger
    }

    /// Write `value` into a field as if the user typed it.
    pub fn test_commit(&mut self, var: &'static str, value: &str) {
        self.form.set_text(var, value);
        self.handle_command(var, 0x0300);
    }

    pub fn test_check(&mut self, var: &'static str, checked: bool) {
        self.form.set_checked(var, checked);
        self.handle_command(var, 0);
    }

    pub fn test_click(&mut self, var: &'static str) {
        self.handle_command(var, 0);
    }

    pub fn test_double_click(&mut self, list: &str) {
        self.double_click(list);
    }

    pub fn test_right_click(&mut self, var: &str) {
        if let Some(hwnd) = self.form.hwnd_by_var(var) {
            self.right_click(hwnd as isize);
        }
    }

    /// Empty the item without the question of `$BTZEROALL`.
    pub fn test_clear(&mut self) {
        form::clear(&self.form, &self.resources);
    }

    pub fn test_clone(&mut self, name: &str) {
        self.new_object(name);
    }

    pub fn test_export_to(&mut self, path: &Path) -> Option<String> {
        self.opts.auto_save = Some(path.to_path_buf());
        self.export();
        self.opts.auto_save = None;
        fs::read_to_string(path).ok()
    }

    pub fn test_bind_guid(&mut self, guid: &str) -> bool {
        self.load_search_result_guid(guid);
        self.guid() == guid
    }

    /// Open a page as a click on its tab does.
    pub fn test_open_page(&mut self, page: usize) {
        self.form.select_tab("$TAB1", page);
        let window = self.form.hwnd as isize;
        let tab = self.form.hwnd_by_var("$TAB1").expect("tab control");
        let id = unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetDlgCtrlID(tab) } as u32;
        let code = TCN_SELCHANGE as u32;
        self.dispatch(UiEvent::Notify { window, id, code });
    }

    /// `(kinds of residents, whether a booster can be chosen)`
    pub fn test_residents(&mut self) -> (usize, bool) {
        self.refresh_residents();
        (self.residents.count(), self.residents.valid())
    }

    pub fn test_load_finder_result(&mut self, guid: &str) {
        self.load_search_result_guid(guid);
    }

    pub fn test_set_picker_result(&mut self, guid: &str) {
        self.picker_seam.picked = Some(guid.to_owned());
    }

    pub fn test_set_picker_percent(&mut self, object: &str, percent: &str) {
        self.picker_seam.percent = Some((object.to_owned(), percent.to_owned()));
    }

    pub fn test_set_picker_replace(&mut self, source: &str, target: &str) {
        self.picker_seam.replace = Some((source.to_owned(), target.to_owned()));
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

    /// Use `root` as `Temp/Population` for the resident lookup.
    pub fn test_set_population_root(&mut self, root: &Path) {
        self.population_root_override = Some(root.to_path_buf());
    }

    pub fn test_messages(&self) -> &Messages {
        &self.messages
    }

    pub fn test_set_current_icon(&mut self, icon: &str) {
        self.current_icon = Some(icon.to_owned());
    }

    pub fn test_quick_load(&mut self) {
        self.load_quick_state();
    }

    pub fn test_key(&mut self, vk: u32, ctrl: bool) {
        self.handle_key(vk, ctrl);
    }

    pub fn test_last_create_request(
        &self,
    ) -> Option<&crate::windows::createmod_ui::CreateModRequest> {
        self.last_create_request.as_ref()
    }
}
