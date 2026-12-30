//! The first start: language, folders, base GUID, welcome page.
//!
//! # First-run marker and crash marker contract
//!
//! `SHOWFIRSTRUN` (54998–55007) writes `no_welcome` as three CRLF-terminated
//! lines in **UTF-8 without BOM**: `$G_VERSION` (`24.10.2022`), the German
//! hint and the English hint. For [`APP_VERSION`] that is exactly 109 bytes
//! (`ö` in `Lösch` is `C3 B6`), matching the observed
//! `restart/state/no_welcome`. [`write_welcome_marker`] / [`show_first_run`]
//! reproduce those bytes. `Temp\app_running` ([`mark_app_running`]) is the
//! exact 16-byte ASCII text `app is running\r\n` (observed 16 B), and
//! `EditorFiles\_tAll\_done` is written by the startup orchestrator as the
//! 6-byte `done\r\n` (observed 6 B; see `modtool-gui::startup`).
//!
//! # Mistakes of the original that are corrected
//!
//! * **`LANGVALID` accepted non-decimal 10-character strings** such as
//!   `14000abc00` because `Int()` stops at the first non-digit. Base GUID
//!   input must now be exactly 10 ASCII digits within
//!   `1400000000..=2100000000` after the legacy 10-character truncation.
//!   Leading/trailing whitespace is trimmed before truncation (AutoIt
//!   counted it and could truncate a valid GUID).
//! * **`SELECTANNOPATH` / first-run path**: the registry result was used
//!   even when empty and replaced a configured `gamepath` when Ctrl forced
//!   the dialog (55274). Empty registry values are rejected, and an
//!   existing configuration keeps its own path.
//! * **`ASKAUTOINSTALL` had a stuck install flag**: with auto-install off,
//!   a NO answer left `$GINSTALLFLAG` untouched (so a previously checked
//!   "Save & Install" installed anyway). [`AutoInstallDecision`] is an
//!   explicit decision; declining yields `install = false`, `install_flag = 0`.
//! * **`G_FIRST_RUN`/`no_welcome` errors** were ignored by `SHOWFIRSTRUN`.
//!   The marker write is now atomic and reported.

use super::*;

/// Why a base-GUID input string was rejected.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BaseGuidInputError {
    /// The input was empty after trimming.
    Empty,
    /// The (possibly truncated) input contained a non-digit character.
    NotDecimal,
    /// The numeric value was outside `1400000000..=2100000000`.
    OutOfRange,
}

impl fmt::Display for BaseGuidInputError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            BaseGuidInputError::Empty => "empty",
            BaseGuidInputError::NotDecimal => "not a decimal number",
            BaseGuidInputError::OutOfRange => "outside 1400000000..=2100000000",
        })
    }
}

/// Result of validating a base-GUID text field (`LANGVALID`, 55013–55030).
///
/// `LANGVALID` truncates inputs longer than 10 characters to the first 10 and
/// writes the truncated value back to the control. That legacy behaviour is
/// preserved (`truncated == true`). Unlike AutoIt's `Int()`, every character
/// of the 10-character value must be an ASCII digit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BaseGuidValidation {
    /// Original input as supplied.
    pub raw: String,
    /// Input after trimming and 10-character truncation; write this back to
    /// the edit control.
    pub normalized: String,
    /// Whether characters were dropped by the 10-character truncation.
    pub truncated: bool,
    /// Parsed GUID when valid.
    pub value: Option<u32>,
    /// Whether the field is valid (green / buttons enabled).
    pub valid: bool,
    /// Why the field is invalid.
    pub error: Option<BaseGuidInputError>,
}

/// Validate a base-GUID input field.
///
/// Legacy 10-character truncation is applied after trimming surrounding
/// whitespace. The normalized value must then be exactly 10 ASCII digits and
/// fall within [`BASE_GUID_LOWEST`]`..=`[`BASE_GUID_HIGHEST`].
pub fn validate_base_guid_input(input: &str) -> BaseGuidValidation {
    let trimmed = input.trim();
    let normalized: String = trimmed.chars().take(10).collect();
    let truncated = trimmed.chars().count() > 10;
    let (value, error) = if normalized.is_empty() {
        (None, Some(BaseGuidInputError::Empty))
    } else if !normalized.bytes().all(|byte| byte.is_ascii_digit()) {
        (None, Some(BaseGuidInputError::NotDecimal))
    } else {
        match normalized.parse::<u64>() {
            Ok(number)
                if (u64::from(BASE_GUID_LOWEST)..=u64::from(BASE_GUID_HIGHEST))
                    .contains(&number) =>
            {
                (Some(number as u32), None)
            }
            _ => (None, Some(BaseGuidInputError::OutOfRange)),
        }
    };
    BaseGuidValidation {
        raw: input.to_owned(),
        normalized,
        truncated,
        value,
        valid: value.is_some(),
        error,
    }
}

/// Whether `path` is an Anno 1800 game folder (`maindata\data0.rda` exists;
/// `LANGVALID` 55013, `SELECTANNOPATH` 64906).
pub fn is_valid_game_folder(path: &Path) -> bool {
    if path.as_os_str().is_empty() {
        return false;
    }
    path.join("maindata").join("data0.rda").is_file()
}

/// Validation state of the first-run dialog controls.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FirstRunValidation {
    /// `maindata\data0.rda` exists in the candidate folder (path field green).
    pub game_folder_ok: bool,
    /// Base-GUID field validation.
    pub base_guid: BaseGuidValidation,
    /// `Start` button enabled: both checks passed (55031–55036).
    pub can_start: bool,
}

/// `LANGVALID` with `$CTRL = 0` (55008–55036): validate the first-run dialog.
pub fn lang_valid_first_run(game_path: &Path, base_guid_input: &str) -> FirstRunValidation {
    let base_guid = validate_base_guid_input(base_guid_input);
    let game_folder_ok = is_valid_game_folder(game_path);
    FirstRunValidation {
        game_folder_ok,
        can_start: game_folder_ok && base_guid.valid,
        base_guid,
    }
}

/// `INILOAD` 55258: show the first-run setup dialog when the config file was
/// missing (`$FILE = -1`) or Ctrl was held at startup (`ISPRESSED(11)`).
pub fn should_show_setup(config_existed: bool, ctrl_held: bool) -> bool {
    !config_existed || ctrl_held
}

/// Return value of `SELECTANNOPATH` (64903–64914): `1`, `0`, `-1`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AnnoPathSelection {
    /// Folder contains `maindata\data0.rda`; `$GGANNOPATH` was updated (1).
    Accepted,
    /// A non-empty folder without `data0.rda` was chosen; path unchanged (0).
    InvalidFolder,
    /// The folder dialog was cancelled / returned an empty path (-1).
    Cancelled,
}

impl AnnoPathSelection {
    /// The numeric AutoIt return value (1, 0, -1).
    pub const fn legacy_code(self) -> i32 {
        match self {
            AnnoPathSelection::Accepted => 1,
            AnnoPathSelection::InvalidFolder => 0,
            AnnoPathSelection::Cancelled => -1,
        }
    }
}

/// State of the first-run language/setup dialog (`INILOAD` 55258–55388).
///
/// The GUI renders the controls; this type holds the values, validates them
/// and applies the "Start" action. The language buttons set both the UI
/// language and the matching game language, exactly like `$BTGER`/`$BTENG`
/// (55352–55386); other languages can be selected programmatically.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FirstRunSetup {
    /// Selected GUI language (`$G_LANG`); default German.
    pub language: Language,
    /// Selected game language (`$G_GAME_LANGUAGE`); default German.
    pub game_language: GameLanguage,
    /// Folder shown in the path field (`$GGANNOPATH`).
    pub game_path: PathBuf,
    /// User name field (`$IUSER`), default `Pogobuckel` (55279).
    pub user_name: String,
    /// Base GUID field (`$IBASE_LANG`), default `1400000000` (55281).
    pub base_guid_input: String,
    /// Texture-quality radio choice, default `Good` (55309).
    pub texture_quality: TextureQuality,
    /// True for a truly fresh setup: applying replaces the synthetic default
    /// `<users>` entry instead of keeping it as a ghost user.
    pub replace_users_on_apply: bool,
}

impl FirstRunSetup {
    /// Fresh setup defaults (no config file): game folder from
    /// [`resolve_game_path`], German UI/game language, `Pogobuckel`,
    /// `1400000000`, texture quality `Good`.
    pub fn fresh(lookup: &dyn RegistryLookup, env: &dyn Fn(&str) -> Option<String>) -> Self {
        let resolution = resolve_game_path(lookup, env);
        Self {
            language: Language::German,
            game_language: Language::German.game_language(),
            game_path: resolution.path,
            user_name: DEFAULT_USER_NAME.to_owned(),
            base_guid_input: guid_text(DEFAULT_BASE_GUID),
            texture_quality: TextureQuality::Good,
            replace_users_on_apply: true,
        }
    }

    /// Setup initialized from an existing configuration (Ctrl-forced dialog,
    /// or `INILOAD` after parsing the INI). Keeps the configured game path,
    /// user and base GUID instead of overwriting them with the registry or
    /// hard-coded defaults (fixes 55279/55281/55274).
    pub fn from_settings(settings: &Settings) -> Self {
        Self {
            language: settings.language,
            game_language: settings.game_language.clone(),
            game_path: settings.game_path.clone(),
            user_name: settings.user_name.clone(),
            base_guid_input: settings.base_guid_text(),
            texture_quality: TextureQuality::Good,
            replace_users_on_apply: false,
        }
    }

    /// Choose fresh defaults or existing settings based on a prior
    /// [`Settings::load`] result.
    pub fn from_load(
        load: &SettingsLoad,
        lookup: &dyn RegistryLookup,
        env: &dyn Fn(&str) -> Option<String>,
    ) -> Self {
        if load.report.existed {
            Self::from_settings(&load.settings)
        } else {
            Self::fresh(lookup, env)
        }
    }

    /// Validate the path and base-GUID fields (`LANGVALID`, first-run branch).
    pub fn validate(&self) -> FirstRunValidation {
        lang_valid_first_run(&self.game_path, &self.base_guid_input)
    }

    /// Language button handler (55352–55386): sets the UI language and the
    /// matching game language.
    pub fn set_ui_language(&mut self, language: Language) {
        self.language = language;
        self.game_language = language.game_language();
    }

    /// Path picker handler (55322–55332): `None`/empty cancels, a valid
    /// folder is accepted and stored, an invalid folder is reported without
    /// changing the current path.
    pub fn select_anno_path(&mut self, selected: Option<&Path>) -> AnnoPathSelection {
        let Some(path) = selected else {
            return AnnoPathSelection::Cancelled;
        };
        if path.as_os_str().is_empty() {
            return AnnoPathSelection::Cancelled;
        }
        if is_valid_game_folder(path) {
            self.game_path = path.to_path_buf();
            AnnoPathSelection::Accepted
        } else {
            AnnoPathSelection::InvalidFolder
        }
    }

    /// "Start" button (55333–55351): validate and produce the configuration
    /// to save.
    ///
    /// The returned [`FirstRunStarted::settings`] is normalized and has the
    /// entered user mapped to the validated base GUID; the caller performs
    /// [`Settings::save`]. [`FirstRunStarted::texture_quality`] is the value
    /// for the following RDA extraction and is not stored in the INI.
    pub fn apply(&self, base: Settings) -> Result<FirstRunStarted, SettingsError> {
        let validation = self.validate();
        if !validation.game_folder_ok {
            return Err(SettingsError::FirstRunInvalid(format!(
                "game folder {} does not contain maindata/data0.rda",
                self.game_path.display()
            )));
        }
        let base_guid = validation.base_guid.value.ok_or_else(|| {
            SettingsError::FirstRunInvalid(format!(
                "base GUID input {:?} is invalid: {}",
                self.base_guid_input,
                validation
                    .base_guid
                    .error
                    .map_or_else(|| "unknown error".to_owned(), |error| error.to_string())
            ))
        })?;
        let mut settings = base;
        if self.replace_users_on_apply {
            settings.users.clear();
        }
        settings.language = self.language;
        settings.game_language = self.game_language.clone();
        settings.game_path = self.game_path.clone();
        let trimmed_name = self.user_name.trim();
        settings.user_name = if trimmed_name.is_empty() {
            DEFAULT_USER_NAME.to_owned()
        } else {
            trimmed_name.to_owned()
        };
        settings.base_guid = base_guid;
        settings.normalize_users();
        Ok(FirstRunStarted {
            settings,
            texture_quality: self.texture_quality,
        })
    }
}

/// Output of [`FirstRunSetup::apply`] ("Start" button).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FirstRunStarted {
    /// Configuration to save with [`Settings::save`].
    pub settings: Settings,
    /// Texture quality for the subsequent RDA extraction (`$G_TEXTURE_QUALITY`);
    /// not persisted.
    pub texture_quality: TextureQuality,
}

/// Parsed `no_welcome` marker (55000–55004, 43059–43064, 43323–43329).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WelcomeMarker {
    /// First line: `$G_VERSION` that last showed the welcome screen.
    pub version: String,
    /// Remaining lines (the localized "delete me" hints).
    pub hints: Vec<String>,
}

/// Read `<app>\no_welcome`; `None` when missing or unreadable.
pub fn read_welcome_marker(app_dir: &Path) -> Option<WelcomeMarker> {
    let path = AppPaths::new(app_dir).no_welcome();
    let bytes = fs::read(path).ok()?;
    let text = decode_marker_text(&bytes);
    let mut lines: Vec<String> = text
        .split('\n')
        .map(|line| line.strip_suffix('\r').unwrap_or(line).to_owned())
        .collect();
    while lines.last().is_some_and(|line| line.is_empty()) {
        lines.pop();
    }
    let version = lines.first().cloned().unwrap_or_default();
    let hints = if lines.len() > 1 {
        lines.split_off(1)
    } else {
        Vec::new()
    };
    Some(WelcomeMarker { version, hints })
}

/// `$G_FIRST_RUN` decision for the current [`APP_VERSION`]
/// (`_STARTUP` 43059–43064, `CACHEINTACT` 43323–43329): true when
/// `no_welcome` is missing, unreadable, or its first line differs from the
/// version.
pub fn first_run_due(app_dir: &Path) -> bool {
    first_run_due_with_version(app_dir, APP_VERSION)
}

/// [`first_run_due`] for an explicit version (e.g. [`APP_VERSION_5_55`]).
pub fn first_run_due_with_version(app_dir: &Path, version: &str) -> bool {
    read_welcome_marker(app_dir).is_none_or(|marker| marker.version != version)
}

/// Write `<app>\no_welcome` exactly like `SHOWFIRSTRUN` (55000–55004): the
/// version line followed by the German and English "delete me" hints, CRLF
/// terminated, **UTF-8 without BOM**.
///
/// The observed original marker (`restart/state/no_welcome`) is 109 bytes for
/// [`APP_VERSION`]: `24.10.2022\r\n` + `Lösch mich, um die Willkommen-Seite
/// wieder zu zeigen.\r\n` (`ö` = `C3 B6`) + `Delete me to show welcome screen
/// again.\r\n`, no byte-order mark. The write is atomic.
/// [`read_welcome_marker`] also accepts CP1252/UTF-16 markers edited by other
/// tools.
pub fn write_welcome_marker(app_dir: &Path, version: &str) -> Result<PathBuf, SettingsError> {
    let path = AppPaths::new(app_dir).no_welcome();
    let text = format!("{version}\r\n{WELCOME_HINT_GERMAN}\r\n{WELCOME_HINT_ENGLISH}\r\n");
    atomic_write(&path, text.as_bytes())?;
    Ok(path)
}

/// Outcome of [`show_first_run`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FirstRunOutcome {
    /// Marker that was written (`no_welcome`).
    pub marker_path: PathBuf,
    /// Welcome help target (`modtool.htm#welcome`), to be shown exclusively
    /// by the GUI/WebView.
    pub target: HelpTarget,
    /// Version written to the marker.
    pub version: String,
}

/// `SHOWFIRSTRUN` (54998–55007): write `no_welcome` and request the
/// `#welcome` help page.
///
/// The embedded IE navigation is replaced by returning a [`HelpTarget`]; the
/// caller displays it and treats `$G_FIRST_RUN` as cleared
/// ([`first_run_due`] becomes false). The help file falls back to German if
/// the current language's HTML is missing.
pub fn show_first_run(
    app_dir: &Path,
    language: Language,
) -> Result<FirstRunOutcome, SettingsError> {
    let marker_path = write_welcome_marker(app_dir, APP_VERSION)?;
    let target = help_target(app_dir, language, HelpAnchor::Welcome);
    Ok(FirstRunOutcome {
        marker_path,
        target,
        version: APP_VERSION.to_owned(),
    })
}

/// Explicit result of [`ask_auto_install`] / [`resolve_auto_install`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AutoInstallDecision {
    /// Whether the completed mod should be installed (`$GINSTALLFLAG > 0`).
    pub install: bool,
    /// Whether the user was asked ("Install MOD?").
    pub prompted: bool,
    /// `$GINSTALLFLAG` value to use: 1 when installing, 0 when not.
    pub install_flag: u32,
}

/// Two-phase form of `ASKAUTOINSTALL` (58842–58849): decide from settings and
/// an optional user answer.
///
/// * `auto_install == true`: installs without asking; `answer` is ignored.
/// * `auto_install == false`: `Some(true)` installs, `Some(false)`/`None`
///   declines. Declining returns `install_flag == 0`, fixing the original
///   which left a previously checked "Save & Install" flag set.
pub fn resolve_auto_install(settings: &Settings, answer: Option<bool>) -> AutoInstallDecision {
    if settings.auto_install {
        AutoInstallDecision {
            install: true,
            prompted: false,
            install_flag: 1,
        }
    } else {
        match answer {
            Some(true) => AutoInstallDecision {
                install: true,
                prompted: true,
                install_flag: 1,
            },
            Some(false) | None => AutoInstallDecision {
                install: false,
                prompted: true,
                install_flag: 0,
            },
        }
    }
}

/// `ASKAUTOINSTALL` without the message box: when auto-install is disabled,
/// `confirm` is called with [`AUTO_INSTALL_QUESTION`] (the caller should
/// translate it and show its YES/NO dialog). The returned decision tells the
/// caller whether to install the mod from `new_mods` (for example through
/// `modtool-mods`' transactional store with `backup_mods` as the collision
/// policy).
pub fn ask_auto_install<F>(settings: &Settings, confirm: F) -> AutoInstallDecision
where
    F: FnOnce(&str) -> bool,
{
    if settings.auto_install {
        return resolve_auto_install(settings, None);
    }
    let answer = confirm(AUTO_INSTALL_QUESTION);
    resolve_auto_install(settings, Some(answer))
}
