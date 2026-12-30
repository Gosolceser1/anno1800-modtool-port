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

/// `$APPMODE_*` editor mode (39146–39151), persisted as `appmode`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[repr(u8)]
pub enum AppMode {
    /// Product editor (`$APPMODE_PRODUCT`, 1).
    #[default]
    Product = 1,
    /// Farm editor (`$APPMODE_FARM`, 2).
    Farm = 2,
    /// Factory editor (`$APPMODE_FACTORY`, 3).
    Factory = 3,
    /// Item editor (`$APPMODE_ITEM`, 4).
    Item = 4,
    /// Ship/vehicle editor (`$APPMODE_VEHICLE`, 5).
    Vehicle = 5,
    /// Public-buildings editor (`$APPMODE_PUBLIC`, 6).
    Public = 6,
}

impl AppMode {
    /// All modes in their numeric order.
    pub const ALL: [AppMode; 6] = [
        AppMode::Product,
        AppMode::Farm,
        AppMode::Factory,
        AppMode::Item,
        AppMode::Vehicle,
        AppMode::Public,
    ];

    /// Numeric `$APPMODE` value.
    pub const fn index(self) -> u8 {
        self as u8
    }

    /// Map a numeric `appmode` value; `None` for anything outside 1–6.
    pub const fn from_index(index: i64) -> Option<Self> {
        match index {
            1 => Some(AppMode::Product),
            2 => Some(AppMode::Farm),
            3 => Some(AppMode::Factory),
            4 => Some(AppMode::Item),
            5 => Some(AppMode::Vehicle),
            6 => Some(AppMode::Public),
            _ => None,
        }
    }
}

/// Texture-quality radio choice of the first-run dialog (55292–55309,
/// 55336–55348). The numeric value is the `-c` argument passed to
/// `RDAEXTRACTFILE` (`graphics+_<q>.dds`, 43892); `NoTextures` is 999.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[repr(u32)]
pub enum TextureQuality {
    /// "Am besten" (~20.2 GB, ~5:00 min), index 0.
    Best = 0,
    /// "Sehr gut" (~7.5 GB, ~4:00 min), index 1.
    VeryGood = 1,
    /// "Gut" (~4.2 GB, ~3:30 min), index 2 (default, `$G_TEXTURE_QUALITY`, 38285).
    #[default]
    Good = 2,
    /// "Mäßig" (~3.2 GB, ~3:00 min), index 3.
    Average = 3,
    /// "Schlecht" (~3.0 GB, ~2:45 min), index 4.
    Bad = 4,
    /// "Keine Texturen" (~1.8 GB, ~2:30 min), index 999.
    NoTextures = 999,
}

impl TextureQuality {
    /// All radio choices in UI order.
    pub const ALL: [TextureQuality; 6] = [
        TextureQuality::Best,
        TextureQuality::VeryGood,
        TextureQuality::Good,
        TextureQuality::Average,
        TextureQuality::Bad,
        TextureQuality::NoTextures,
    ];

    /// Numeric value used for the extraction filter.
    pub const fn index(self) -> u32 {
        self as u32
    }

    /// Map a numeric texture-quality value.
    pub const fn from_index(index: u32) -> Option<Self> {
        match index {
            0 => Some(TextureQuality::Best),
            1 => Some(TextureQuality::VeryGood),
            2 => Some(TextureQuality::Good),
            3 => Some(TextureQuality::Average),
            4 => Some(TextureQuality::Bad),
            999 => Some(TextureQuality::NoTextures),
            _ => None,
        }
    }
}

/// One `user=base_guid` mapping from the `<users>` block (55101–55105,
/// 55233–55243) or the About user combo (65514–65522).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserBaseGuid {
    /// Author/user name (`$ODICTUSERS` key).
    pub name: String,
    /// Base GUID assigned to that user (`$ODICTUSERS` item).
    pub base_guid: u32,
}

impl UserBaseGuid {
    /// Create a user mapping.
    pub fn new(name: impl Into<String>, base_guid: u32) -> Self {
        Self {
            name: name.into(),
            base_guid,
        }
    }
}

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

    /// Reconcile the current user's `<users>` mapping with `base_guid`.
    ///
    /// If a mapping exists case-insensitively, its position and case are
    /// kept, its GUID becomes `base_guid`, and `user_name` adopts that
    /// spelling so `user_name`/`<users>` round-trip identically. If no
    /// mapping exists, one is appended.
    pub fn normalize_users(&mut self) {
        let canonical = normalize_user_list(&mut self.users, &self.user_name, self.base_guid);
        self.user_name = canonical;
    }

    /// The `<users>` mapping that [`Settings::render_ini`] will write: a
    /// clone with the current user reconciled, without mutating `self`.
    pub fn effective_users(&self) -> Vec<UserBaseGuid> {
        let mut users = self.users.clone();
        normalize_user_list(&mut users, &self.user_name, self.base_guid);
        users
    }

    /// `render_ini` and `normalize_users` share this view.
    fn effective_user_state(&self) -> (Vec<UserBaseGuid>, String) {
        let mut users = self.users.clone();
        let canonical = normalize_user_list(&mut users, &self.user_name, self.base_guid);
        (users, canonical)
    }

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

    /// Load `<app_dir>\AssetEditor.ini`, returning effective defaults when
    /// the file is missing.
    ///
    /// A missing file is not an error: the report has `existed == false`,
    /// which is the signal for the first-run dialog. Malformed values fall
    /// back to defaults and are listed in the report warnings. The configured
    /// game language is never rewritten here.
    pub fn load(app_dir: &Path) -> Result<SettingsLoad, SettingsError> {
        let paths = AppPaths::new(app_dir);
        let path = paths.config_file();
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                let settings = Settings::default();
                let game_texts_missing = !paths.texts_xml(&settings.game_language).is_file();
                return Ok(SettingsLoad {
                    report: SettingsLoadReport {
                        path,
                        existed: false,
                        encoding: settings.encoding,
                        bytes: 0,
                        keys_loaded: 0,
                        unknown_keys: 0,
                        users_loaded: 0,
                        legacy_lang_gui_de: false,
                        game_texts_missing,
                        warnings: Vec::new(),
                    },
                    settings,
                });
            }
            Err(source) => return Err(io_error(&path, source)),
        };
        let (text, encoding) = decode_text(&bytes);
        let mut parse = Settings::parse(&text);
        parse.settings.encoding = encoding;
        let game_texts_missing = !paths.texts_xml(&parse.settings.game_language).is_file();
        let mut warnings = parse.warnings;
        if game_texts_missing && paths.source_xml_dir().is_dir() {
            warnings.push(format!(
                "game text file {} is missing; effective game language falls back to English \
                 while the configured lang={} is preserved",
                paths.texts_xml(&parse.settings.game_language).display(),
                parse.settings.game_language.as_str()
            ));
        }
        Ok(SettingsLoad {
            settings: parse.settings,
            report: SettingsLoadReport {
                path,
                existed: true,
                encoding,
                bytes: bytes.len(),
                keys_loaded: parse.keys_loaded,
                unknown_keys: parse.unknown_keys,
                users_loaded: parse.users_loaded,
                legacy_lang_gui_de: parse.legacy_lang_gui_de,
                game_texts_missing,
                warnings,
            },
        })
    }

    /// Parse INI text without touching the filesystem.
    ///
    /// Missing keys keep their defaults, malformed known values keep the
    /// default and produce a warning, unknown lines are preserved in
    /// [`Settings::extra_lines`], and malformed `<users>` lines are preserved
    /// in [`Settings::extra_user_lines`].
    pub fn parse(text: &str) -> SettingsParse {
        parse_ini(text)
    }

    /// Select a user in the About dialog combo (`$IUSER` event,
    /// 65645–65652).
    ///
    /// * Known user (case-insensitive): becomes the current user and its
    ///   stored base GUID replaces `base_guid`.
    /// * Unknown user: is added with the current `base_guid`; the current
    ///   base GUID is kept.
    /// * Empty name: no change (`selected = false`).
    pub fn select_user(&mut self, name: &str) -> UserSelection {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return UserSelection {
                selected: false,
                added: false,
                user_name: self.user_name.clone(),
                base_guid: self.base_guid,
            };
        }
        if let Some(entry) = self
            .users
            .iter()
            .find(|user| user.name.eq_ignore_ascii_case(trimmed))
            .cloned()
        {
            self.user_name = entry.name.clone();
            self.base_guid = entry.base_guid;
            return UserSelection {
                selected: true,
                added: false,
                user_name: entry.name,
                base_guid: entry.base_guid,
            };
        }
        self.users
            .push(UserBaseGuid::new(trimmed.to_owned(), self.base_guid));
        self.user_name = trimmed.to_owned();
        UserSelection {
            selected: true,
            added: true,
            user_name: self.user_name.clone(),
            base_guid: self.base_guid,
        }
    }

    /// Set `base_guid` within the supported range and reconcile the current
    /// user's mapping.
    pub fn set_base_guid(&mut self, base_guid: u32) -> Result<(), SettingsError> {
        if !(BASE_GUID_LOWEST..=BASE_GUID_HIGHEST).contains(&base_guid) {
            return Err(SettingsError::BaseGuidOutOfRange(base_guid));
        }
        self.base_guid = base_guid;
        self.normalize_users();
        Ok(())
    }

    /// `$BTSETTINGSCLOSE` (65734–65737): commit the user field and the base
    /// GUID field, adding the user if it is new and updating the mapping of
    /// an existing user (the original only added when absent, leaving stale
    /// mappings).
    pub fn update_current_user(
        &mut self,
        user_name: &str,
        base_guid: u32,
    ) -> Result<(), SettingsError> {
        if !(BASE_GUID_LOWEST..=BASE_GUID_HIGHEST).contains(&base_guid) {
            return Err(SettingsError::BaseGuidOutOfRange(base_guid));
        }
        let trimmed = user_name.trim();
        self.user_name = if trimmed.is_empty() {
            DEFAULT_USER_NAME.to_owned()
        } else {
            trimmed.to_owned()
        };
        self.base_guid = base_guid;
        self.normalize_users();
        Ok(())
    }

    /// `$BTBASEGUIDINC`/`$BTBASEGUIDDEC` (65653–65660): move by `steps`
    /// thousand-GUID steps; the last thousand is left free for new objects.
    pub fn adjust_base_guid(&mut self, steps: i32) -> u32 {
        let current = if (BASE_GUID_LOWEST..=BASE_GUID_HIGHEST).contains(&self.base_guid) {
            i64::from(self.base_guid)
        } else {
            i64::from(DEFAULT_BASE_GUID)
        };
        let target = (current + i64::from(steps) * 1000).clamp(
            i64::from(BASE_GUID_LOWEST),
            i64::from(BASE_GUID_HIGHEST) - 1000,
        );
        self.base_guid = target as u32;
        self.normalize_users();
        self.base_guid
    }

    /// Apply the About dialog's base GUID input (`LANGVALID($BTNEWBASEGUID)`,
    /// 55037–55053). Sets the validated value and reconciles users only when
    /// the input is valid; invalid input leaves settings untouched so the
    /// disabled Close button cannot commit it.
    pub fn try_set_base_guid_input(&mut self, input: &str) -> BaseGuidValidation {
        let validation = validate_base_guid_input(input);
        if let Some(value) = validation.value {
            self.base_guid = value;
            self.normalize_users();
        }
        validation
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

/// Result of [`Settings::select_user`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserSelection {
    /// Whether a user is selected (false for an empty name).
    pub selected: bool,
    /// Whether a new mapping was added.
    pub added: bool,
    /// Current user name after the selection.
    pub user_name: String,
    /// Current base GUID after the selection.
    pub base_guid: u32,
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

/// Result of [`Settings::parse`].
#[derive(Debug, Clone)]
pub struct SettingsParse {
    /// Parsed values with defaults applied.
    pub settings: Settings,
    /// Non-fatal problems found while parsing.
    pub warnings: Vec<String>,
    /// Number of recognised `key=value` lines (including duplicates and
    /// values that fell back to defaults).
    pub keys_loaded: usize,
    /// Number of valid `<users>` entry lines (including duplicates).
    pub users_loaded: usize,
    /// Number of unknown `key=value` lines preserved in
    /// [`Settings::extra_lines`].
    pub unknown_keys: usize,
    /// Whether the legacy `lang_gui=DE` spelling was seen.
    pub legacy_lang_gui_de: bool,
    /// Whether the `<users>` block reached EOF without `</users>`.
    pub unterminated_users_block: bool,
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

/// Parse helper: `"1"`/`"0"` plus common textual booleans.
fn parse_bool(value: &str) -> Option<bool> {
    match value.trim().to_ascii_lowercase().as_str() {
        "1" | "true" | "yes" | "on" => Some(true),
        "0" | "false" | "no" | "off" => Some(false),
        _ => None,
    }
}

fn bool_digit(value: bool) -> u8 {
    u8::from(value)
}

fn parse_i32(value: &str) -> Option<i32> {
    value
        .parse::<i64>()
        .ok()
        .and_then(|number| i32::try_from(number).ok())
}

/// Validate a persisted base GUID / user-mapping GUID: 10 ASCII digits in
/// `1400000000..=2100000000`.
fn parse_guid_value(value: &str) -> Option<u32> {
    let trimmed = value.trim();
    if trimmed.len() != 10 || !trimmed.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let number: u64 = trimmed.parse().ok()?;
    if (u64::from(BASE_GUID_LOWEST)..=u64::from(BASE_GUID_HIGHEST)).contains(&number) {
        Some(number as u32)
    } else {
        None
    }
}

fn invalid_value(
    warnings: &mut Vec<String>,
    line_no: usize,
    key: &str,
    value: &str,
    expected: &str,
) {
    warnings.push(format!(
        "line {line_no}: invalid value {value:?} for {key:?} ({expected}); keeping the default"
    ));
}

fn push_kv(out: &mut String, key: &str, value: impl fmt::Display) {
    out.push_str(key);
    out.push('=');
    use std::fmt::Write as _;
    let _ = write!(out, "{value}");
    out.push_str("\r\n");
}

/// Find or add the mapping for `user_name`, set its GUID to `base_guid`, and
/// return the canonical spelling to store in `user_name`.
fn normalize_user_list(users: &mut Vec<UserBaseGuid>, user_name: &str, base_guid: u32) -> String {
    let wanted = if user_name.trim().is_empty() {
        DEFAULT_USER_NAME
    } else {
        user_name
    };
    if let Some(entry) = users
        .iter_mut()
        .find(|user| user.name.eq_ignore_ascii_case(wanted))
    {
        entry.base_guid = base_guid;
        entry.name.clone()
    } else {
        users.push(UserBaseGuid::new(wanted, base_guid));
        wanted.to_owned()
    }
}

fn apply_bool(
    field: &mut bool,
    value: &str,
    warnings: &mut Vec<String>,
    line_no: usize,
    key: &str,
) {
    match parse_bool(value) {
        Some(parsed) => *field = parsed,
        None => invalid_value(warnings, line_no, key, value, "expected 0/1 or true/false"),
    }
}

fn apply_i32(field: &mut i32, value: &str, warnings: &mut Vec<String>, line_no: usize, key: &str) {
    match parse_i32(value) {
        Some(parsed) => *field = parsed,
        None => invalid_value(warnings, line_no, key, value, "expected a 32-bit integer"),
    }
}

fn apply_non_empty_string(
    field: &mut String,
    value: &str,
    warnings: &mut Vec<String>,
    line_no: usize,
    key: &str,
) {
    if value.is_empty() {
        warnings.push(format!(
            "line {line_no}: empty value for {key:?}; keeping the default {:?}",
            field
        ));
    } else {
        *field = value.to_owned();
    }
}

fn upsert_user(users: &mut Vec<UserBaseGuid>, name: &str, base_guid: u32) {
    if let Some(entry) = users
        .iter_mut()
        .find(|user| user.name.eq_ignore_ascii_case(name))
    {
        entry.base_guid = base_guid;
    } else {
        users.push(UserBaseGuid::new(name, base_guid));
    }
}

/// The `INILOAD` parser (55135–55251) with exact keys, lossless preservation
/// and defaults for malformed values.
fn parse_ini(text: &str) -> SettingsParse {
    let mut settings = Settings::default();
    // The default user mapping is synthetic until the file is read; only
    // explicit `<users>` entries and the current user are kept below.
    settings.users.clear();
    let mut warnings: Vec<String> = Vec::new();
    let mut extras: Vec<String> = Vec::new();
    let mut extra_user_lines: Vec<String> = Vec::new();
    let mut users: Vec<UserBaseGuid> = Vec::new();
    let mut in_users = false;
    let mut keys_loaded = 0usize;
    let mut users_loaded = 0usize;
    let mut unknown_keys = 0usize;
    let mut legacy_lang_gui_de = false;

    for (index, raw_line) in text.split('\n').enumerate() {
        let line_no = index + 1;
        let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
        let trimmed = line.trim();

        if in_users {
            if trimmed.eq_ignore_ascii_case("</users>") {
                in_users = false;
                continue;
            }
            if trimmed.is_empty() {
                continue;
            }
            // Split at the LAST '=' so user names may contain '='. The old
            // StringSplit(line, "=") + count==2 check dropped such users.
            if let Some((name_part, value_part)) = trimmed.rsplit_once('=') {
                let name = name_part.trim();
                let value = value_part.trim();
                if !name.is_empty()
                    && let Some(base_guid) = parse_guid_value(value)
                {
                    upsert_user(&mut users, name, base_guid);
                    users_loaded += 1;
                    continue;
                }
            }
            warnings.push(format!(
                "line {line_no}: malformed <users> entry {trimmed:?}; preserved verbatim"
            ));
            extra_user_lines.push(line.to_owned());
            continue;
        }

        if trimmed.eq_ignore_ascii_case("<users>") {
            in_users = true;
            continue;
        }
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.starts_with('#') || trimmed.starts_with(';') {
            extras.push(line.to_owned());
            continue;
        }
        let Some((raw_key, raw_value)) = line.split_once('=') else {
            // Bare lines are not interpreted (the old trailing-line
            // `$GGANNOPATH = $LINE` after EOF was unreachable dead code);
            // preserve them so nothing is lost.
            extras.push(line.to_owned());
            continue;
        };
        let key = raw_key.trim();
        let value = raw_value.trim();
        let lower = key.to_ascii_lowercase();
        let mut recognized = true;
        match lower.as_str() {
            "lang_gui" => {
                if value.eq_ignore_ascii_case("DE") {
                    // Legacy spelling from 55140: any case matched because
                    // AutoIt StringInStr is case-insensitive by default.
                    settings.language = Language::German;
                    legacy_lang_gui_de = true;
                } else {
                    match value.parse::<i64>() {
                        Ok(index) => {
                            match usize::try_from(index).ok().and_then(Language::from_index) {
                                Some(language) => settings.language = language,
                                None => invalid_value(
                                    &mut warnings,
                                    line_no,
                                    key,
                                    value,
                                    "expected 0..=10 or DE",
                                ),
                            }
                        }
                        Err(_) => invalid_value(
                            &mut warnings,
                            line_no,
                            key,
                            value,
                            "expected 0..=10 or DE",
                        ),
                    }
                }
            }
            "lang" => match GameLanguage::new(value) {
                Ok(language) => settings.game_language = language,
                Err(_) => warnings.push(format!(
                    "line {line_no}: invalid game language {value:?}; keeping {:?}",
                    settings.game_language.as_str()
                )),
            },
            "gamepath" => {
                if value.is_empty() {
                    warnings.push(format!(
                        "line {line_no}: empty gamepath; keeping {:?}",
                        settings.game_path.display()
                    ));
                } else {
                    settings.game_path = PathBuf::from(value);
                }
            }
            "editor" => {
                apply_non_empty_string(&mut settings.editor, value, &mut warnings, line_no, key)
            }
            "appmode" => match value.parse::<i64>().ok().and_then(AppMode::from_index) {
                Some(mode) => settings.app_mode = mode,
                None => invalid_value(&mut warnings, line_no, key, value, "expected 1..=6"),
            },
            "screenx" => apply_i32(&mut settings.window_x, value, &mut warnings, line_no, key),
            "screeny" => apply_i32(&mut settings.window_y, value, &mut warnings, line_no, key),
            "base_guid" => match parse_guid_value(value) {
                Some(base_guid) => settings.base_guid = base_guid,
                None => invalid_value(
                    &mut warnings,
                    line_no,
                    key,
                    value,
                    "expected a 10-digit GUID in 1400000000..=2100000000",
                ),
            },
            "switch_effect" => apply_bool(
                &mut settings.switch_effect,
                value,
                &mut warnings,
                line_no,
                key,
            ),
            "scan_anno_mod_folder" => apply_bool(
                &mut settings.scan_anno_mod_folder,
                value,
                &mut warnings,
                line_no,
                key,
            ),
            "use_cache" => apply_bool(&mut settings.use_cache, value, &mut warnings, line_no, key),
            "use_global_menu" => apply_bool(
                &mut settings.use_global_menu,
                value,
                &mut warnings,
                line_no,
                key,
            ),
            "item_preview" => apply_bool(
                &mut settings.item_preview,
                value,
                &mut warnings,
                line_no,
                key,
            ),
            "backup_mods" => apply_bool(
                &mut settings.backup_mods,
                value,
                &mut warnings,
                line_no,
                key,
            ),
            "autoinstall" => apply_bool(
                &mut settings.auto_install,
                value,
                &mut warnings,
                line_no,
                key,
            ),
            "autoinstallmodels" => apply_bool(
                &mut settings.auto_install_models,
                value,
                &mut warnings,
                line_no,
                key,
            ),
            "desaturate_value" => apply_i32(
                &mut settings.desaturate_value,
                value,
                &mut warnings,
                line_no,
                key,
            ),
            "manual_guid" => apply_bool(
                &mut settings.manual_guid,
                value,
                &mut warnings,
                line_no,
                key,
            ),
            "list_font" => {
                apply_non_empty_string(&mut settings.list_font, value, &mut warnings, line_no, key)
            }
            "docklands_autosave" => apply_bool(
                &mut settings.docklands_autosave,
                value,
                &mut warnings,
                line_no,
                key,
            ),
            "research_autosave" => apply_bool(
                &mut settings.research_autosave,
                value,
                &mut warnings,
                line_no,
                key,
            ),
            "docklands_bonus" => apply_bool(
                &mut settings.docklands_bonus,
                value,
                &mut warnings,
                line_no,
                key,
            ),
            "use_f_keys" => {
                apply_bool(&mut settings.use_f_keys, value, &mut warnings, line_no, key)
            }
            "research_bonus" => apply_bool(
                &mut settings.research_bonus,
                value,
                &mut warnings,
                line_no,
                key,
            ),
            "user_name" => {
                apply_non_empty_string(&mut settings.user_name, value, &mut warnings, line_no, key)
            }
            "latest_datafile" => apply_non_empty_string(
                &mut settings.latest_data_file,
                value,
                &mut warnings,
                line_no,
                key,
            ),
            "hide_unsupported" => apply_bool(
                &mut settings.hide_unsupported,
                value,
                &mut warnings,
                line_no,
                key,
            ),
            "animation" => apply_bool(&mut settings.animation, value, &mut warnings, line_no, key),
            "resettriggers" => apply_bool(
                &mut settings.create_reset_triggers,
                value,
                &mut warnings,
                line_no,
                key,
            ),
            "pck_overwrite" => apply_bool(
                &mut settings.pck_overwrite,
                value,
                &mut warnings,
                line_no,
                key,
            ),
            "pck_create_info" => apply_bool(
                &mut settings.pck_create_info,
                value,
                &mut warnings,
                line_no,
                key,
            ),
            "modtool_first" => apply_bool(
                &mut settings.modtool_first,
                value,
                &mut warnings,
                line_no,
                key,
            ),
            "listview" => match parse_i32(value) {
                Some(style) if (0..=4).contains(&style) => settings.listview_style = style,
                _ => invalid_value(&mut warnings, line_no, key, value, "expected 0..=4"),
            },
            "g_autoshipcargo" => apply_bool(
                &mut settings.auto_ship_cargo,
                value,
                &mut warnings,
                line_no,
                key,
            ),
            "g_debug" => apply_bool(&mut settings.debug, value, &mut warnings, line_no, key),
            "warning_ignore" => apply_bool(
                &mut settings.warning_ignore,
                value,
                &mut warnings,
                line_no,
                key,
            ),
            "last_product" => settings.last_product = value.to_owned(),
            "last_farm" => settings.last_farm = value.to_owned(),
            "last_factory" => settings.last_factory = value.to_owned(),
            "last_item" => settings.last_item = value.to_owned(),
            "last_vehicle" => settings.last_vehicle = value.to_owned(),
            "last_public" => settings.last_public = value.to_owned(),
            "auto_ismainfactory" => apply_bool(
                &mut settings.auto_handle_main_factory,
                value,
                &mut warnings,
                line_no,
                key,
            ),
            "xmllint_options" => settings.xmllint_options = value.to_owned(),
            "deepscan" => apply_bool(&mut settings.deep_scan, value, &mut warnings, line_no, key),
            "intro" => apply_bool(&mut settings.intro, value, &mut warnings, line_no, key),
            _ => {
                recognized = false;
                unknown_keys += 1;
                extras.push(line.to_owned());
            }
        }
        if recognized {
            keys_loaded += 1;
        }
    }

    if in_users {
        warnings.push(
            "<users> block reached end of file without </users>; parsed entries were kept"
                .to_owned(),
        );
    }

    settings.users = users;
    settings.extra_lines = extras;
    settings.extra_user_lines = extra_user_lines;
    settings.normalize_users();

    SettingsParse {
        settings,
        warnings,
        keys_loaded,
        users_loaded,
        unknown_keys,
        legacy_lang_gui_de,
        unterminated_users_block: in_users,
    }
}
