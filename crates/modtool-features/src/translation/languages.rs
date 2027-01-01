//! The languages of the program and of the game.

use super::*;

/// The eleven UI languages of `$G_LANG_NAMES`/`$G_LANG_SUFFIX` (38952–38953).
///
/// The index of a variant is the `$G_LANG` / `$RES` value used by AutoIt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Language {
    /// English (`eng`, `texts_english.xml`).
    #[default]
    English,
    /// German (`ger`, `texts_german.xml`).
    German,
    /// French (`fra`, `texts_french.xml`).
    French,
    /// Italian (`ita`, `texts_italian.xml`).
    Italian,
    /// Chinese (`chn`, `texts_chinese.xml`).
    Chinese,
    /// Japanese (`jap`, `texts_japanese.xml`).
    Japanese,
    /// Korean (`kor`, `texts_korean.xml`).
    Korean,
    /// Polish (`pol`, `texts_polish.xml`).
    Polish,
    /// Russian (`rus`, `texts_russian.xml`).
    Russian,
    /// Spanish (`spa`, `texts_spanish.xml`).
    Spanish,
    /// Taiwanese (`twn`, `texts_taiwanese.xml`).
    Taiwanese,
}

/// The text files of the game that a mod adds to: `$G_LANGUAGE_TEXTFILES`
/// (38954), one for each language the game can show.
///
/// The game ships `texts_brazilian.xml` and `texts_portuguese.xml` too, but
/// its language table has these eleven entries only, so it never opens the
/// two and a mod gets no file for them. Where a mod already holds one,
/// [`other_text_files`] keeps it in step.
pub const GAME_TEXT_FILES: [&str; 11] = [
    "texts_english.xml",
    "texts_german.xml",
    "texts_french.xml",
    "texts_italian.xml",
    "texts_chinese.xml",
    "texts_japanese.xml",
    "texts_korean.xml",
    "texts_polish.xml",
    "texts_russian.xml",
    "texts_spanish.xml",
    "texts_taiwanese.xml",
];

impl Language {
    /// All languages in `$G_LANG_*` order.
    pub const ALL: [Language; 11] = [
        Language::English,
        Language::German,
        Language::French,
        Language::Italian,
        Language::Chinese,
        Language::Japanese,
        Language::Korean,
        Language::Polish,
        Language::Russian,
        Language::Spanish,
        Language::Taiwanese,
    ];

    /// 0-based `$G_LANG` index.
    pub const fn index(self) -> usize {
        self as usize
    }

    /// Language for a `$G_LANG` / `$RES` index, if in range.
    pub const fn from_index(index: usize) -> Option<Language> {
        match index {
            0 => Some(Language::English),
            1 => Some(Language::German),
            2 => Some(Language::French),
            3 => Some(Language::Italian),
            4 => Some(Language::Chinese),
            5 => Some(Language::Japanese),
            6 => Some(Language::Korean),
            7 => Some(Language::Polish),
            8 => Some(Language::Russian),
            9 => Some(Language::Spanish),
            10 => Some(Language::Taiwanese),
            _ => None,
        }
    }

    /// `$G_LANG_NAMES` entry ("English", "German", ...).
    pub const fn gui_name(self) -> &'static str {
        match self {
            Language::English => "English",
            Language::German => "German",
            Language::French => "French",
            Language::Italian => "Italian",
            Language::Chinese => "Chinese",
            Language::Japanese => "Japanese",
            Language::Korean => "Korean",
            Language::Polish => "Polish",
            Language::Russian => "Russian",
            Language::Spanish => "Spanish",
            Language::Taiwanese => "Taiwanese",
        }
    }

    /// `$G_LANG_SUFFIX` entry ("eng", "ger", ...).
    pub const fn suffix(self) -> &'static str {
        match self {
            Language::English => "eng",
            Language::German => "ger",
            Language::French => "fra",
            Language::Italian => "ita",
            Language::Chinese => "chn",
            Language::Japanese => "jap",
            Language::Korean => "kor",
            Language::Polish => "pol",
            Language::Russian => "rus",
            Language::Spanish => "spa",
            Language::Taiwanese => "twn",
        }
    }

    /// Lower-cased game language name used for `texts_<name>.xml` and
    /// `texts_<name>.cache` (`GAMESWITCHLANG`, 52959).
    pub const fn game_language_name(self) -> &'static str {
        match self {
            Language::English => "english",
            Language::German => "german",
            Language::French => "french",
            Language::Italian => "italian",
            Language::Chinese => "chinese",
            Language::Japanese => "japanese",
            Language::Korean => "korean",
            Language::Polish => "polish",
            Language::Russian => "russian",
            Language::Spanish => "spanish",
            Language::Taiwanese => "taiwanese",
        }
    }

    /// `$G_LANGUAGE_TEXTFILES` entry ("texts_english.xml", ...; 38954).
    pub const fn text_file_name(self) -> &'static str {
        match self {
            Language::English => "texts_english.xml",
            Language::German => "texts_german.xml",
            Language::French => "texts_french.xml",
            Language::Italian => "texts_italian.xml",
            Language::Chinese => "texts_chinese.xml",
            Language::Japanese => "texts_japanese.xml",
            Language::Korean => "texts_korean.xml",
            Language::Polish => "texts_polish.xml",
            Language::Russian => "texts_russian.xml",
            Language::Spanish => "texts_spanish.xml",
            Language::Taiwanese => "texts_taiwanese.xml",
        }
    }

    /// GUI translation file name (`local\trans_<suffix>.xml`, 44197/74591).
    pub const fn gui_file_name(self) -> &'static str {
        match self {
            Language::English => "trans_eng.xml",
            Language::German => "trans_ger.xml",
            Language::French => "trans_fra.xml",
            Language::Italian => "trans_ita.xml",
            Language::Chinese => "trans_chn.xml",
            Language::Japanese => "trans_jap.xml",
            Language::Korean => "trans_kor.xml",
            Language::Polish => "trans_pol.xml",
            Language::Russian => "trans_rus.xml",
            Language::Spanish => "trans_spa.xml",
            Language::Taiwanese => "trans_twn.xml",
        }
    }

    /// Look up a language by the GUI choice name (case-insensitive).
    pub fn from_gui_name(name: &str) -> Option<Language> {
        let name = name.trim();
        Language::ALL
            .into_iter()
            .find(|language| language.gui_name().eq_ignore_ascii_case(name))
    }

    /// Look up a language by `$G_LANG_SUFFIX` (case-insensitive).
    pub fn from_suffix(suffix: &str) -> Option<Language> {
        let suffix = suffix.trim();
        Language::ALL
            .into_iter()
            .find(|language| language.suffix().eq_ignore_ascii_case(suffix))
    }

    /// Look up a language by game language name (`german`, `taiwanese`, ...).
    pub fn from_game_language(name: &str) -> Option<Language> {
        let name = name.trim();
        Language::ALL
            .into_iter()
            .find(|language| language.game_language_name().eq_ignore_ascii_case(name))
    }

    /// The game language selected by `GAMESWITCHLANG` for this UI language.
    pub fn game_language(self) -> GameLanguage {
        GameLanguage::from_language(self)
    }
}

impl FromStr for Language {
    type Err = TranslationError;

    /// Accepts a 0-based index, a GUI name, a suffix or a game language name.
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let trimmed = value.trim();
        if let Ok(index) = trimmed.parse::<usize>()
            && let Some(language) = Language::from_index(index)
        {
            return Ok(language);
        }
        Language::from_gui_name(trimmed)
            .or_else(|| Language::from_game_language(trimmed))
            .or_else(|| Language::from_suffix(trimmed))
            .ok_or_else(|| TranslationError::InvalidLanguage(value.to_owned()))
    }
}

/// A validated game language name (`$G_GAME_LANGUAGE`).
///
/// Unlike the fixed UI language table, any safe identifier is accepted so the
/// additional retail files (`texts_brazilian.xml`, `texts_portuguese.xml`) can
/// be read directly. Names are trimmed and lower-cased; path separators, dots
/// and other filename hazards are rejected.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct GameLanguage(String);

impl Default for GameLanguage {
    fn default() -> Self {
        Self::english()
    }
}

impl GameLanguage {
    /// The default English game language.
    pub fn english() -> Self {
        Self("english".to_owned())
    }

    /// Validate and normalize a game language name.
    pub fn new(value: &str) -> Result<Self, TranslationError> {
        let normalized = value.trim().to_ascii_lowercase();
        if normalized.is_empty()
            || !normalized
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
        {
            return Err(TranslationError::InvalidGameLanguage(value.to_owned()));
        }
        Ok(Self(normalized))
    }

    /// Game language matching a UI language (`GAMESWITCHLANG`).
    pub fn from_language(language: Language) -> Self {
        Self(language.game_language_name().to_owned())
    }

    /// Canonical lower-case name.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// `texts_<name>.xml`.
    pub fn text_file_name(&self) -> String {
        format!("texts_{}.xml", self.0)
    }

    /// The game texts the program shows (44247): `texts_<name>.cache` in `Temp`.
    pub fn cache_file_name(&self) -> String {
        format!("texts_{}.cache", self.0)
    }

    /// Mod-relative game text path: `data/config/gui/texts_<name>.xml`
    /// (`READMODLANGTEXT`, 44535).
    pub fn text_relative_path(&self) -> PathBuf {
        PathBuf::from("data")
            .join("config")
            .join("gui")
            .join(self.text_file_name())
    }
}

impl fmt::Display for GameLanguage {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl FromStr for GameLanguage {
    type Err = TranslationError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::new(value)
    }
}

/// Resolve the game language to use for a game-texts directory.
///
/// Fixes `INILOAD` (55202–55204), which fell back to German when
/// `source_xml\texts_<lang>.xml` was missing. The Rust default/fallback is
/// English. Returns the requested language when its file exists, otherwise
/// English (even if the English file is also absent; callers have no text to
/// load either way).
pub fn resolve_game_language_fallback(
    requested: &GameLanguage,
    game_texts_dir: &Path,
) -> GameLanguage {
    if game_texts_dir.join(requested.text_file_name()).is_file() {
        requested.clone()
    } else {
        GameLanguage::english()
    }
}

/// Report of [`refresh_texts`] (`REFRESHTEXTS` 44653–44668 text pass,
/// `DOREFRESH` first loop 44559–44572, `READMODLANGTEXT` 44531–44558).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RefreshTextsReport {
    /// Mod folders actually inspected (entries after the `-`/`.` skip).
    pub folders_scanned: usize,
    /// Mod folders whose `texts_<language>.xml` existed and parsed.
    pub files_loaded: usize,
    /// Mod folders without a language file (dictionary left unchanged, like
    /// `READMODLANGTEXT` returning `0`).
    pub missing_files: usize,
    /// Files that could not be read/parsed: `(path, message)`; remaining
    /// folders are still processed.
    pub errors: Vec<(PathBuf, String)>,
    /// Dictionary entries (re)written across all loaded files.
    pub entries_updated: usize,
    /// Entries that replaced an existing dictionary key.
    pub replaced_existing: usize,
    /// Entries missing `<GUID>`/`<Text>` or with an empty GUID.
    pub skipped_entries: usize,
    /// `[AssetData(...) Text]` placeholders substituted.
    pub asset_data_replaced: usize,
    /// Unique new-GUIDs (`>= $G_BASEGUIDLOWEST`, `ADDUSEDGUID`) in first-seen order.
    pub used_guids: Vec<String>,
}

/// `REFRESHTEXTS($GUID_FOLDER = "", $DIRECT = 0)` (44653–44668) text pass:
/// loads `data/config/gui/texts_<game_language>.xml` from the mod folders of
/// `folder` into `dictionary` via `READMODLANGTEXT`
/// ([`GameTextDictionary::read_mod_lang_text_file`], first `DOREFRESH` loop
/// 44559–44572).
///
/// * `direct == false` (`$DIRECT = 0`): every child directory of `folder`
///   (the source default `$GGTARGET` = `new_mods` is the caller's choice),
///   skipping names starting with `-` or `.`; a missing/unreadable `folder`
///   yields an empty report (`_FILELISTTOARRAY` `@error`).
/// * `direct == true` (`$DIRECT = 1`): `folder` is itself one mod folder; a
///   folder string starting with `-` or `.` is skipped like the source's
///   `$ARR[$T]` check.
///
/// Missing language files leave the dictionary untouched and are counted in
/// `missing_files` (the source `READMODLANGTEXT` returned `0`); parse/read
/// errors are collected in `errors` and do not abort the remaining folders.
/// Later mods override earlier entries (the source removes and re-adds the
/// key); folder names are visited in case-insensitive sorted order while
/// AutoIt's `_FILELISTTOARRAY` order is OS dependent. Read-only; no files
/// are written. The second `DOREFRESH` loop (icon/input/output/region scans,
/// 44573–44651) is not part of this translation helper.
pub fn refresh_texts(
    dictionary: &mut GameTextDictionary,
    folder: &Path,
    game_language: &GameLanguage,
    direct: bool,
) -> RefreshTextsReport {
    let mut report = RefreshTextsReport::default();
    let mod_folders: Vec<PathBuf> = if direct {
        let text = folder.to_string_lossy();
        if text.starts_with('-') || text.starts_with('.') {
            Vec::new()
        } else {
            vec![folder.to_path_buf()]
        }
    } else {
        let Ok(entries) = std::fs::read_dir(folder) else {
            return report;
        };
        let mut names: Vec<String> = Vec::new();
        for entry in entries.flatten() {
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            if !file_type.is_dir() || file_type.is_symlink() {
                continue;
            }
            let Ok(name) = entry.file_name().into_string() else {
                continue;
            };
            if name.starts_with('-') || name.starts_with('.') {
                continue;
            }
            names.push(name);
        }
        names.sort_by(|left, right| {
            left.to_ascii_lowercase()
                .cmp(&right.to_ascii_lowercase())
                .then_with(|| left.cmp(right))
        });
        names.into_iter().map(|name| folder.join(name)).collect()
    };

    let relative = game_language.text_relative_path();
    for mod_folder in mod_folders {
        report.folders_scanned += 1;
        let path = mod_folder.join(&relative);
        match dictionary.read_mod_lang_text_file(&path) {
            Ok(read) => {
                if read.loaded {
                    report.files_loaded += 1;
                } else {
                    report.missing_files += 1;
                }
                report.entries_updated += read.entries_updated;
                report.replaced_existing += read.replaced_existing;
                report.skipped_entries += read.skipped_entries;
                report.asset_data_replaced += read.asset_data_replaced;
                for guid in read.used_guids {
                    if !report.used_guids.contains(&guid) {
                        report.used_guids.push(guid);
                    }
                }
            }
            Err(error) => report.errors.push((path, error.to_string())),
        }
    }
    report
}

/// `$APPDIR\local\trans_<suffix>.xml`.
pub fn local_translation_path(app_dir: &Path, language: Language) -> PathBuf {
    app_dir.join("local").join(language.gui_file_name())
}

/// `$APPDIR\html\<suffix>\modtool.htm` (`SETLANG`, 52969).
pub fn html_home_path(app_dir: &Path, language: Language) -> PathBuf {
    app_dir
        .join("html")
        .join(language.suffix())
        .join("modtool.htm")
}

/// Port of `SORTER` (67472–67476): the mod-folder prefix. `"_"` when
/// `modtool_first` is enabled (`modtool_first=1`, the AutoIt default), empty
/// otherwise. Callers compose `<new_mods>\<sort_prefix><mod name>` themselves
/// (or `<game>\mods\...` for game-relative updates) and pass the resulting
/// explicit path; this module never guesses the root or prefix.
pub fn sort_prefix(modtool_first: bool) -> &'static str {
    if modtool_first { "_" } else { "" }
}
