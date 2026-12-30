//! INISAVE: writing the file.

use super::*;

impl Settings {
    /// Serialise the configuration exactly as `INISAVE` orders it.
    ///
    /// Legacy keys 1–44 keep their original order. `deepscan` and `intro`
    /// follow **only when non-default (`false`)**; preserved unknown lines
    /// come next; the `<users>` block is last. Lines end with CRLF (including
    /// the final `</users>\r\n`) and no BOM is added by this function. The
    /// current user mapping is reconciled in the rendered output even if
    /// `self` was edited directly.
    pub fn render_ini(&self) -> String {
        let (users, user_name) = self.effective_user_state();
        let mut out = String::new();
        push_kv(&mut out, "lang_gui", self.language.index());
        push_kv(&mut out, "lang", self.game_language.as_str());
        push_kv(&mut out, "gamepath", self.game_path.display());
        push_kv(&mut out, "editor", &self.editor);
        push_kv(&mut out, "appmode", self.app_mode.index());
        push_kv(&mut out, "screenX", self.window_x);
        push_kv(&mut out, "screenY", self.window_y);
        push_kv(&mut out, "base_guid", self.base_guid);
        push_kv(&mut out, "switch_effect", bool_digit(self.switch_effect));
        push_kv(
            &mut out,
            "scan_anno_mod_folder",
            bool_digit(self.scan_anno_mod_folder),
        );
        push_kv(&mut out, "use_cache", bool_digit(self.use_cache));
        push_kv(
            &mut out,
            "use_global_menu",
            bool_digit(self.use_global_menu),
        );
        push_kv(&mut out, "item_preview", bool_digit(self.item_preview));
        push_kv(&mut out, "backup_mods", bool_digit(self.backup_mods));
        push_kv(&mut out, "autoinstall", bool_digit(self.auto_install));
        push_kv(
            &mut out,
            "autoinstallmodels",
            bool_digit(self.auto_install_models),
        );
        push_kv(&mut out, "desaturate_value", self.desaturate_value);
        push_kv(&mut out, "manual_guid", bool_digit(self.manual_guid));
        push_kv(&mut out, "list_font", &self.list_font);
        push_kv(
            &mut out,
            "docklands_autosave",
            bool_digit(self.docklands_autosave),
        );
        push_kv(
            &mut out,
            "research_autosave",
            bool_digit(self.research_autosave),
        );
        push_kv(
            &mut out,
            "docklands_bonus",
            bool_digit(self.docklands_bonus),
        );
        push_kv(&mut out, "use_f_keys", bool_digit(self.use_f_keys));
        push_kv(&mut out, "research_bonus", bool_digit(self.research_bonus));
        push_kv(&mut out, "user_name", &user_name);
        push_kv(&mut out, "latest_datafile", &self.latest_data_file);
        push_kv(
            &mut out,
            "hide_unsupported",
            bool_digit(self.hide_unsupported),
        );
        push_kv(&mut out, "animation", bool_digit(self.animation));
        push_kv(
            &mut out,
            "resettriggers",
            bool_digit(self.create_reset_triggers),
        );
        push_kv(&mut out, "pck_overwrite", bool_digit(self.pck_overwrite));
        push_kv(
            &mut out,
            "pck_create_info",
            bool_digit(self.pck_create_info),
        );
        push_kv(&mut out, "modtool_first", bool_digit(self.modtool_first));
        push_kv(&mut out, "listview", self.listview_style);
        push_kv(
            &mut out,
            "g_autoShipCargo",
            bool_digit(self.auto_ship_cargo),
        );
        push_kv(&mut out, "g_debug", bool_digit(self.debug));
        push_kv(&mut out, "warning_ignore", bool_digit(self.warning_ignore));
        push_kv(&mut out, "last_product", &self.last_product);
        push_kv(&mut out, "last_farm", &self.last_farm);
        push_kv(&mut out, "last_factory", &self.last_factory);
        push_kv(&mut out, "last_item", &self.last_item);
        push_kv(&mut out, "last_vehicle", &self.last_vehicle);
        push_kv(&mut out, "last_public", &self.last_public);
        push_kv(
            &mut out,
            "auto_isMainFactory",
            bool_digit(self.auto_handle_main_factory),
        );
        push_kv(&mut out, "xmllint_options", &self.xmllint_options);
        // Keys added by the Rust port (see module docs): originally either
        // read-only or not persisted at all. Only non-default values are
        // emitted so a default/first-run file stays byte-identical to the
        // original 44-key INISAVE output (923-byte evidence shape).
        if !self.deep_scan {
            push_kv(&mut out, "deepscan", bool_digit(self.deep_scan));
        }
        if !self.intro {
            push_kv(&mut out, "intro", bool_digit(self.intro));
        }
        for line in &self.extra_lines {
            out.push_str(line);
            out.push_str("\r\n");
        }
        out.push_str("<users>\r\n");
        for user in &users {
            out.push_str(&user.name);
            out.push('=');
            out.push_str(&guid_text(user.base_guid));
            out.push_str("\r\n");
        }
        for line in &self.extra_user_lines {
            out.push_str(line);
            out.push_str("\r\n");
        }
        out.push_str("</users>\r\n");
        out
    }

    /// Save the configuration atomically as `<app_dir>\AssetEditor.ini`.
    ///
    /// On success the file is encoded with `self.encoding`; if the current
    /// encoding is Windows-1252 and the content is not representable, UTF-8
    /// is written instead and the preference is upgraded.
    pub fn save(&mut self, app_dir: &Path) -> Result<SaveOutcome, SettingsError> {
        let path = AppPaths::new(app_dir).config_file();
        self.save_file(&path)
    }

    /// Save the configuration atomically to an explicit path.
    pub fn save_file(&mut self, path: &Path) -> Result<SaveOutcome, SettingsError> {
        self.normalize_users();
        let text = self.render_ini();
        let requested = self.encoding;
        let (bytes, used) = match encode_text(&text, requested) {
            Ok(bytes) => (bytes, requested),
            Err(SettingsError::Encode { .. }) if requested == TextEncoding::Windows1252 => {
                let bytes = encode_text(&text, TextEncoding::Utf8)?;
                (bytes, TextEncoding::Utf8)
            }
            Err(other) => return Err(other),
        };
        atomic_write(path, &bytes)?;
        self.encoding = used;
        Ok(SaveOutcome {
            path: path.to_path_buf(),
            encoding: used,
            upgraded_encoding: used != requested,
            bytes: bytes.len(),
        })
    }
}

/// Outcome of [`Settings::save`] / [`Settings::save_file`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveOutcome {
    /// File that was written.
    pub path: PathBuf,
    /// Encoding actually used.
    pub encoding: TextEncoding,
    /// True when a Windows-1252 file had to be upgraded to UTF-8.
    pub upgraded_encoding: bool,
    /// Number of bytes written.
    pub bytes: usize,
}

fn bool_digit(value: bool) -> u8 {
    u8::from(value)
}

fn push_kv(out: &mut String, key: &str, value: impl fmt::Display) {
    out.push_str(key);
    out.push('=');
    use std::fmt::Write as _;
    let _ = write!(out, "{value}");
    out.push_str("\r\n");
}
