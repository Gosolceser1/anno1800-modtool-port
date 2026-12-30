//! INILOAD: reading the file.

use super::*;

impl Settings {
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

/// Parse helper: `"1"`/`"0"` plus common textual booleans.
fn parse_bool(value: &str) -> Option<bool> {
    match value.trim().to_ascii_lowercase().as_str() {
        "1" | "true" | "yes" | "on" => Some(true),
        "0" | "false" | "no" | "off" => Some(false),
        _ => None,
    }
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
