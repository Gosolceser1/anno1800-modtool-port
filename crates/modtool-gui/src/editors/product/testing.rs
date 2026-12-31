//! Access for the tests.

use std::path::Path;

use super::*;

impl ProductApp {
    /// Load a product; `false` when another editor is responsible for it.
    pub fn test_load(&mut self, guid: &str) -> bool {
        self.load_search_result_guid(guid);
        self.model.as_ref().is_some_and(|model| model.guid == guid)
    }

    pub fn test_form(&self) -> &NativeForm {
        &self.form
    }

    /// Go on with a copy called `name`.
    pub fn test_clone(&mut self, name: &str) {
        self.picker_seam.picked = Some(name.to_owned());
        self.new_object();
    }

    /// Save only the ModOps file.
    pub fn test_export_to(&mut self, path: &Path) -> Option<String> {
        self.opts.auto_save = Some(path.to_path_buf());
        self.export_product();
        self.opts.auto_save = None;
        std::fs::read_to_string(path).ok()
    }
}
