//! Saving and loading a set of sessions.

use super::*;

impl WorldMapApp {
    /// Save the map, then pack the session mod to `Sessions` (77425).
    pub(super) fn save_set(&mut self) {
        let hwnd = self.form.hwnd;
        let Some(editor) = self.editor.as_ref() else {
            return;
        };
        self.messages.busy(hwnd, "Saving...", COL_BACKCOLOR);
        let saved = editor.save_fc().map_err(|error| error.to_string());
        self.messages.hide();
        if let Err(error) = saved {
            self.messages.error(hwnd, &error);
            return;
        }
        let Some(name) = self.messages.prompt(hwnd, "Save session set as", "", false) else {
            return;
        };
        if name.contains(['\\', '/', ':', '*', '?', '"', '<', '>', '|']) {
            let text = format!("{} {name}", translate(self.lang, "Illegal name:"));
            self.messages.error(hwnd, &text);
            return;
        }
        let file = if name.to_lowercase().ends_with(".7z") {
            name
        } else {
            format!("{name}.7z")
        };
        let package = paths::home(&self.resources).join("Sessions").join(file);
        match zip_pack(&self.resources, &package, &self.layout.session_mod_dir()) {
            Ok(()) => self.messages.info(hwnd, "Success.", 500, COL_BACKCOLOR),
            Err(error) => self.messages.error(hwnd, &error),
        }
    }

    /// Replace the session mod with a saved set and open it (77211).
    pub(super) fn load_set(&mut self) {
        let folder = paths::home(&self.resources).join("Sessions");
        let _ = std::fs::create_dir_all(&folder);
        let (owner, title) = (self.form.hwnd, "Available session sets");
        let package = choose_file(owner, self.lang, &self.resources, title, &folder, "7z");
        if let Some(package) = package.filter(|package| package.is_file()) {
            self.install_set(&package);
        }
    }

    pub fn install_set(&mut self, package: &Path) {
        let temp = paths::home(&self.resources).join("Temp").join("SessionSet");
        let _ = std::fs::remove_dir_all(&temp);
        let source = temp.join(SESSIONS_MOD_FOLDER);
        let result = zip_unpack(&self.resources, package, &temp, "*").and_then(|()| {
            if !source.is_dir() {
                return Err(format!("{} is not a set of sessions.", package.display()));
            }
            paths::replace_mod(&source, &self.layout.mods_dir(), SESSIONS_MOD_FOLDER)
        });
        let _ = std::fs::remove_dir_all(&temp);
        match result {
            Ok(_) => {
                self.messages
                    .info(self.form.hwnd, "Success.", 500, COL_BACKCOLOR);
                self.open();
            }
            Err(error) => self.messages.error(self.form.hwnd, &error),
        }
    }
}
