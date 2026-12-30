//! `AssetEditor.ini`: INILOAD and INISAVE.
//!
//! # AssetEditor.ini schema, encoding and observed first-run contract
//!
//! `INISAVE` rewrites the whole file in a fixed order. [`Settings::render_ini`]
//! emits the 44 legacy keys in the original order. The two keys this port
//! made round-trip (`deepscan`, `intro`) are appended only when they differ
//! from the original effective default (`true`/`1`), followed by preserved
//! unknown lines and the `<users>` block. A default/first-run configuration
//! therefore has the exact original 47-line shape: no BOM, CRLF after every
//! line including `</users>`, and 923 bytes for the observed first-run values
//! (`_research/original-run/restart/state/AssetEditor.ini`: defaults plus the
//! sandbox `gamepath`, `screenX=2587`, `screenY=27`). The exit snapshot
//! (`AssetEditor.ini-final`, 924 bytes) differs only in
//! `lang_gui=0`/`lang=english`/`appmode=6`/`screenX=2633`/`screenY=73`/
//! `autoinstallmodels=1` and round-trips byte-for-byte. `Settings::save`
//! writes whatever values the [`Settings`] struct holds; propagating editor
//! session changes (`appmode`, coordinates, language, last_* selections) and
//! calling save on exit is the caller's job, so a port session that never
//! updates `app_mode` keeps `appmode=1` instead of the observed exit value
//! `appmode=6`.
//!
//! AutoIt writes ANSI (`FileOpen(..., 2)`), which on the historical German
//! target is Windows-1252. The port reads UTF-8 with/without BOM, UTF-8, or
//! Windows-1252 (in that order); the detected encoding is remembered and
//! preserved on save. A value that cannot be represented in Windows-1252
//! (for example a Cyrillic user name) upgrades the file to UTF-8 instead of
//! losing data. ASCII files are detected as UTF-8, which is byte-identical
//! for ASCII. Writes are staged to a temporary sibling and renamed, so a
//! crash or full disk cannot truncate the existing configuration.
//!
//! Scalar keys are matched **exactly**, case-insensitively, after trimming
//! key/value whitespace (the old parser used `StringInStr`, so any line
//! *containing* a key matched and order decided which key won). Values keep
//! everything after the first `=`. Unknown keys, comments (`#`/`;`) and bare
//! lines are preserved verbatim after the known keys. Malformed known values
//! fall back to the effective default and are reported in
//! [`SettingsLoadReport::warnings`].
//!
//! The `<users>` block maps `user=base_guid`. It is parsed until
//! `</users>` or EOF. Entries are split at the **last** `=` so user names may
//! contain `=`; names are deduplicated case-insensitively (last GUID wins,
//! first spelling/position kept). Empty names, non-numeric GUIDs and GUIDs
//! outside `1400000000..=2100000000` are not dropped: they are preserved
//! verbatim in [`Settings::extra_user_lines`] and reported. The current
//! user's mapping is always kept equal to the scalar `base_guid`
//! ([`Settings::normalize_users`]).
//!
//! `use_cache` is now loaded and `deepscan`/`intro` are persisted only when
//! non-default; see the deviations below.
//!
//! # Mistakes of the original that are corrected
//!
//! * **`use_cache` was never read** (saved at 55067, used at 61317 via a
//!   hard-coded `"1"`). It is now loaded as a boolean and
//!   [`prepare_exit`] only requests cache writing when enabled.
//! * **`deepscan` was read-only** (55172–55173, no `INISAVE` line). It is
//!   now saved, but only when `false`: the default (`true`) is omitted so
//!   the rewritten file stays byte-identical to the original 44-key
//!   `INISAVE` output.
//! * **`<users>` parsing** split on *every* `=` (`StringSplit`, 55237), so
//!   a user name containing `=` was silently dropped; duplicate spellings
//!   differed by case in `Scripting.Dictionary` and were written twice.
//!   Entries are now split at the last `=` and deduplicated
//!   case-insensitively. Malformed entries are preserved, not dropped.
//! * **User mapping drift.** `INILOAD` pre-added the default user
//!   `Pogobuckel → 1400000000` (55128), so a first run with another name
//!   wrote a ghost user and omitted the real one; the About dialog only
//!   added a mapping when the user did not exist (65737), so editing an
//!   existing user's base GUID left its mapping stale. The current user's
//!   mapping is now always reconciled with `base_guid`, and first-run apply
//!   replaces the synthetic default mapping.
//! * **INILOAD key matching** used case-insensitive substring tests in a
//!   fixed order; a key such as `not_lang=` or a value containing a key
//!   name could overwrite another setting. Matching is exact.
//! * **INILOAD language fallback mutated the persisted language** when the
//!   text file was missing (55202–55204), losing the user's choice if the
//!   file appeared later (e.g. after extraction). `game_language` now keeps
//!   the configured value; [`Settings::effective_game_language`] resolves
//!   the fallback at use time (English, matching `translation.rs`, never
//!   German as the old code did).
//! * **INILOAD trailing-line assignment** (55248–55249) was unreachable
//!   dead code (after EOF, `FileReadLine` errors again). It is not ported;
//!   a bare trailing line is preserved as an unknown line and never
//!   overwrites `gamepath`.
//! * **Malformed values**: out-of-range `lang_gui` could index past the
//!   language tables, non-numeric values relied on AutoIt `Int()` coercion,
//!   and `base_guid` was never validated on load. Invalid values now fall
//!   back to documented defaults with a warning. Booleans additionally
//!   accept `true/false/yes/no/on/off`.
//! * **`CREATEABOUTGUI` GUID spinner** capped increment at
//!   `HIGHEST - 1000` (65655), so `2100000000` or values above
//!   `2099999000` could jump *down*. [`Settings::adjust_base_guid`] clamps
//!   to `2100000000`/`1400000000`.
//! * **Unknown and malformed configuration content** is preserved instead
//!   of being discarded by the next full rewrite: unknown scalar keys,
//!   comments, bare lines and malformed `<users>` lines round-trip in
//!   [`Settings::extra_lines`] / [`Settings::extra_user_lines`].

use super::*;

mod parse;
mod users;
mod values;
mod write;

pub use parse::*;
pub use users::*;
pub use values::*;
pub use write::*;

/// The complete `AssetEditor.ini` configuration and effective AutoIt global
/// defaults.
///
/// Every field documents its AutoIt key, global variable and effective
/// default. The struct is plain data so GUI code can bind controls directly;
/// methods that maintain invariants are [`Settings::normalize_users`],
/// [`Settings::set_base_guid`], [`Settings::update_current_user`],
/// [`Settings::adjust_base_guid`], [`Settings::try_set_base_guid_input`] and
/// [`Settings::select_user`]. [`Settings::save`] normalises before writing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    /// Encoding used when saving; updated by [`Settings::load`] and by an
    /// automatic Windows-1252 → UTF-8 upgrade. Not an INI key.
    pub encoding: TextEncoding,
    /// `lang_gui` — `$G_LANG` (55120, 55202, default 1 = German).
    pub language: Language,
    /// `lang` — `$G_GAME_LANGUAGE` (55121, default `german`). This is the
    /// configured value; use [`Settings::effective_game_language`] for the
    /// existing-file fallback.
    pub game_language: GameLanguage,
    /// `gamepath` — `$GGANNOPATH` (default `C:\Games\Anno 1800`).
    pub game_path: PathBuf,
    /// `editor` — `$G_EDITOR` (38872, default `notepad.exe`).
    pub editor: String,
    /// `appmode` — `$APPMODE` (39153, default 1 = Product).
    pub app_mode: AppMode,
    /// `screenX` — `$G_GUI_X` (39563, default -1 = centre).
    pub window_x: i32,
    /// `screenY` — `$G_GUI_Y` (39564, default -1 = centre).
    pub window_y: i32,
    /// `base_guid` — `$G_BASEGUID` (38957, default 1400000000).
    pub base_guid: u32,
    /// `switch_effect` — `$G_FLICKER` (38417, default 0).
    pub switch_effect: bool,
    /// `scan_anno_mod_folder` — `$G_SCANANNOMODFOLDER` (38868, default 1).
    pub scan_anno_mod_folder: bool,
    /// `use_cache` — `$G_USECACHE` (39282, default 1). Was saved but never
    /// loaded; now honoured by [`prepare_exit`] and [`prepare_restart`].
    pub use_cache: bool,
    /// `use_global_menu` — `$G_USE_GLOBAL_MENU` (38478, default 1).
    pub use_global_menu: bool,
    /// `item_preview` — `$G_ITEM_PREVIEW` (38467, default 1).
    pub item_preview: bool,
    /// `backup_mods` — `$G_BACKUPMODS` (38479, default 0).
    pub backup_mods: bool,
    /// `autoinstall` — `$G_AUTOINSTALL` (38377, default 1).
    pub auto_install: bool,
    /// `autoinstallmodels` — `$G_AUTOINSTALLMODELS` (38378, default 0).
    pub auto_install_models: bool,
    /// `desaturate_value` — `$G_DESATURATE_VALUE` (38341, default 0).
    pub desaturate_value: i32,
    /// `manual_guid` — `$G_MANUAL_GUID` (38399, default 0).
    pub manual_guid: bool,
    /// `list_font` — `$G_LVFONT` (38671, default `Bookman Old Style`).
    pub list_font: String,
    /// `docklands_autosave` — `$G_DOCKLANDS_AUTOSAVE` (38570, default 0).
    pub docklands_autosave: bool,
    /// `research_autosave` — `$G_RESEARCH_AUTOSAVE` (38571, default 0).
    pub research_autosave: bool,
    /// `docklands_bonus` — `$G_BONUS_MOD_DOCKLANDS` (38568, default 1).
    pub docklands_bonus: bool,
    /// `use_f_keys` — `$G_USE_F_KEYS` (38303, default 0).
    pub use_f_keys: bool,
    /// `research_bonus` — `$G_BONUS_MOD_RESEARCH` (38567, default 1).
    pub research_bonus: bool,
    /// `user_name` — `$G_MOD_AUTHOR` (38960, default `Pogobuckel`).
    pub user_name: String,
    /// `latest_datafile` — `$G_LATEST_DATAFILE` (INILOAD 55124, default
    /// `data22.rda`).
    pub latest_data_file: String,
    /// `hide_unsupported` — `$G_HIDE_UNSUPPORTED` (effective default 1 from
    /// INILOAD 55129; the top-level declaration is 0 at 38522).
    pub hide_unsupported: bool,
    /// `animation` — `$G_ANIMATION` (38566, default 1).
    pub animation: bool,
    /// `resettriggers` — `$G_CREATE_RESET_TRIGGER` (38492, default 0).
    pub create_reset_triggers: bool,
    /// `pck_overwrite` — `$G_OVERWRITE_PCK` (38565, default 0).
    pub pck_overwrite: bool,
    /// `pck_create_info` — `$G_PACKAGE_CREATE_INFO` (39697, default 1).
    pub pck_create_info: bool,
    /// `modtool_first` — `$G_MODTOOL_FIRST` (38564, default 1).
    pub modtool_first: bool,
    /// `listview` — `$G_QLOAD_STYLE` (38523, default 1; valid 0–4).
    pub listview_style: i32,
    /// `g_autoShipCargo` — `$G_AUTOSHIPCARGO` (39616, default 1).
    pub auto_ship_cargo: bool,
    /// `g_debug` — `$G_DEBUG` (38499/42901, default 0).
    pub debug: bool,
    /// `warning_ignore` — `$ONCE_IGNORE` (38331, default 0).
    pub warning_ignore: bool,
    /// `last_product` — `$G_LF_PRODUCT` (`_STARTUP` 43027, default 1010192).
    pub last_product: String,
    /// `last_farm` — `$G_LF_FARM` (`_STARTUP` 43028, default 1010330).
    pub last_farm: String,
    /// `last_factory` — `$G_LF_FACTORY` (`_STARTUP` 43029, default 1010324).
    pub last_factory: String,
    /// `last_item` — `$G_LF_ITEM` (`_STARTUP` 43030, default 192450).
    pub last_item: String,
    /// `last_vehicle` — `$G_LF_VEHICLE` (`_STARTUP` 43026, default 112084).
    pub last_vehicle: String,
    /// `last_public` — `$G_LF_PUBLIC` (`_STARTUP` 43025, default 1010362).
    pub last_public: String,
    /// `auto_isMainFactory` — `$G_HANDLEMAINFAC` (38491, default 1).
    pub auto_handle_main_factory: bool,
    /// `xmllint_options` — `$G_XMLLINT` (INILOAD 55133, default
    /// `--format --encode ISO-8859-1`). Legacy, unused by the application.
    pub xmllint_options: String,
    /// `deepscan` — `$G_DEEPSCAN` (38407/55131, default 1). Previously read
    /// but never saved; now written only when `false` (non-default) so a
    /// default file keeps the original 44-key `INISAVE` shape.
    pub deep_scan: bool,
    /// `intro` — `$G_INTRO` (38487, default 1). New key; the original never
    /// persisted it. Written only when `false` (non-default).
    pub intro: bool,
    /// `<users>` block — `$ODICTUSERS` user → base GUID mappings. The
    /// current user is always present after normalisation.
    pub users: Vec<UserBaseGuid>,
    /// Unknown scalar keys, comments and bare lines preserved verbatim and
    /// written back after the known keys.
    pub extra_lines: Vec<String>,
    /// Malformed `<users>` lines preserved verbatim and written back inside
    /// the block after the valid entries.
    pub extra_user_lines: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        let base_guid = DEFAULT_BASE_GUID;
        let user_name = DEFAULT_USER_NAME.to_owned();
        Self {
            encoding: TextEncoding::Windows1252,
            language: Language::German,
            game_language: Language::German.game_language(),
            game_path: PathBuf::from(DEFAULT_GAME_PATH),
            editor: DEFAULT_EDITOR.to_owned(),
            app_mode: AppMode::Product,
            window_x: -1,
            window_y: -1,
            base_guid,
            switch_effect: false,
            scan_anno_mod_folder: true,
            use_cache: true,
            use_global_menu: true,
            item_preview: true,
            backup_mods: false,
            auto_install: true,
            auto_install_models: false,
            desaturate_value: 0,
            manual_guid: false,
            list_font: DEFAULT_LIST_FONT.to_owned(),
            docklands_autosave: false,
            research_autosave: false,
            docklands_bonus: true,
            use_f_keys: false,
            research_bonus: true,
            user_name: user_name.clone(),
            latest_data_file: DEFAULT_LATEST_DATAFILE.to_owned(),
            hide_unsupported: true,
            animation: true,
            create_reset_triggers: false,
            pck_overwrite: false,
            pck_create_info: true,
            modtool_first: true,
            listview_style: 1,
            auto_ship_cargo: true,
            debug: false,
            warning_ignore: false,
            last_product: DEFAULT_LAST_PRODUCT.to_owned(),
            last_farm: DEFAULT_LAST_FARM.to_owned(),
            last_factory: DEFAULT_LAST_FACTORY.to_owned(),
            last_item: DEFAULT_LAST_ITEM.to_owned(),
            last_vehicle: DEFAULT_LAST_VEHICLE.to_owned(),
            last_public: DEFAULT_LAST_PUBLIC.to_owned(),
            auto_handle_main_factory: true,
            xmllint_options: DEFAULT_XMLLINT_OPTIONS.to_owned(),
            deep_scan: true,
            intro: true,
            users: vec![UserBaseGuid::new(user_name, base_guid)],
            extra_lines: Vec::new(),
            extra_user_lines: Vec::new(),
        }
    }
}

impl Settings {
    /// `SORTER()` (67472–67476): `"_"` when `modtool_first` is enabled,
    /// otherwise empty.
    pub fn sort_prefix(&self) -> &'static str {
        sort_prefix(self.modtool_first)
    }

    /// `texts_<game language>.xml` exists?
    pub fn has_game_texts(&self, app_dir: &Path) -> bool {
        AppPaths::new(app_dir)
            .texts_xml(&self.game_language)
            .is_file()
    }

    /// Effective game language with the INILOAD fallback applied.
    ///
    /// The configured [`Settings::game_language`] is never overwritten. If
    /// `source_xml\texts_<lang>.xml` is missing, this returns English (the
    /// fallback chosen by the translation backend; the old code fell back to
    /// German). See [`crate::translation::resolve_game_language_fallback`].
    pub fn effective_game_language(&self, app_dir: &Path) -> GameLanguage {
        self.effective_game_language_from(&AppPaths::new(app_dir).source_xml_dir())
    }

    /// [`Settings::effective_game_language`] with an explicit game-texts
    /// directory.
    pub fn effective_game_language_from(&self, game_texts_dir: &Path) -> GameLanguage {
        resolve_game_language_fallback(&self.game_language, game_texts_dir)
    }

    /// The current user's base GUID as the 10-digit string used by the GUI
    /// fields and INI file.
    pub fn base_guid_text(&self) -> String {
        guid_text(self.base_guid)
    }

    /// Resolve the main-window origin for a desktop size (`INILOAD`
    /// 55252–55257).
    ///
    /// If either stored coordinate is exactly `-1`, both are centred on the
    /// desktop for the 1600×692 window (`$G_GUI_W`/`$G_GUI_H`); otherwise
    /// the stored `screenX`/`screenY` are returned unchanged. AutoIt used
    /// floating-point division and passed the result to `WinMove`; integer
    /// division matches the truncated pixel position.
    pub fn window_origin(&self, desktop_width: i32, desktop_height: i32) -> (i32, i32) {
        if self.window_x == -1 || self.window_y == -1 {
            (
                (desktop_width - MAIN_WINDOW_WIDTH) / 2,
                (desktop_height - MAIN_WINDOW_HEIGHT) / 2,
            )
        } else {
            (self.window_x, self.window_y)
        }
    }

    /// `$BTCHOOSEEDITOR` (65620–65623): accept the chosen editor only when
    /// the file exists.
    pub fn set_editor_if_exists(&mut self, path: &Path) -> bool {
        if path.is_file() {
            self.editor = path.to_string_lossy().into_owned();
            true
        } else {
            false
        }
    }

    /// `_PATHSPLIT` label text `$PSFILE & $PSEXT` shown in the About dialog
    /// (65541–65543): the executable's file name, or the whole string if it
    /// has no file-name component.
    pub fn editor_display_name(&self) -> String {
        editor_display_name(&self.editor)
    }
}

/// File-name label used by the About dialog (`_PATHSPLIT`).
pub fn editor_display_name(editor: &str) -> String {
    Path::new(editor)
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| editor.to_owned())
}

/// Result of [`Settings::load`].
#[derive(Debug, Clone)]
pub struct SettingsLoad {
    /// Effective configuration (defaults for a missing file).
    pub settings: Settings,
    /// Metadata about the file and parsing.
    pub report: SettingsLoadReport,
}

/// Metadata from [`Settings::load`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingsLoadReport {
    /// Config file that was (or would have been) read.
    pub path: PathBuf,
    /// Whether the file existed.
    pub existed: bool,
    /// Detected encoding.
    pub encoding: TextEncoding,
    /// File size in bytes.
    pub bytes: usize,
    /// Recognised `key=value` lines.
    pub keys_loaded: usize,
    /// Unknown `key=value` lines preserved.
    pub unknown_keys: usize,
    /// Valid `<users>` entry lines.
    pub users_loaded: usize,
    /// Legacy `lang_gui=DE` was used.
    pub legacy_lang_gui_de: bool,
    /// `source_xml\texts_<configured language>.xml` is missing. The
    /// configured language is still preserved; see
    /// [`Settings::effective_game_language`].
    pub game_texts_missing: bool,
    /// Non-fatal problems (malformed values, missing game text file, ...).
    pub warnings: Vec<String>,
}

impl SettingsLoadReport {
    /// `INILOAD` 55258: the first-run dialog is shown when the config file is
    /// missing or Ctrl is held while starting.
    pub fn needs_setup(&self, ctrl_held: bool) -> bool {
        should_show_setup(self.existed, ctrl_held)
    }
}
