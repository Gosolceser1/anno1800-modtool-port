//! AutoIt translation/localization backend port.
//!
//! This module is a direct port of the live translation functions of
//! `_research/autoit/AssetEditor.decoded.au3` (hash `0D2723C6…EF22F716`). It
//! contains the backend only: language state, the GUI translation dictionary,
//! the game text dictionary, mod language XML readers/writers and the parser
//! behind the Ctrl+Shift+T translation editor. Window creation, list views,
//! quick-choice dialogs, input dialogs, app reload and progress display stay
//! in the GUI layer.
//!
//! # Source map
//!
//! | AutoIt function | Lines | Rust API |
//! |---|---|---|
//! | language tables (`$G_LANG_NAMES`, `$G_LANG_SUFFIX`, `$G_LANGUAGE_TEXTFILES`, `$G_BASEGUIDLOWEST`) | 38952–38958 | [`Language`], [`GameLanguage`], [`BASE_GUID_LOWEST`] |
//! | `CREATEGUITRANS` | 44195–44214 | [`GuiTranslations::load_or_create`], [`GuiTranslations::load`] |
//! | `TXTCORRECTSTRANGEHEX` | 44215–44219 | [`txt_correct_strange_hex`], [`clean_game_text`] |
//! | `CREATELANGUAGE` | 44220–44264 | [`GameTextDictionary::from_caches`] |
//! | `READMODLANGTEXT` | 44531–44558 | [`GameTextDictionary::read_mod_lang_text`], [`GameTextDictionary::read_mod_lang_text_file`] |
//! | `REFRESHTEXTS` / `DOREFRESH` text pass | 44653–44668 / 44559–44572 | [`refresh_texts`], [`RefreshTextsReport`] |
//! | `TEXTFORID` | 44854–44868 | [`GameTextDictionary::text_for_id`], [`GameTextDictionary::text_for_id_clean`] |
//! | `TEXTSFORIDS` | 44869–44884 | [`GameTextDictionary::texts_for_ids`] |
//! | `GUI_TRANSLATE` | 51879–51887 | [`GuiTranslations::translate`], [`gui_translate`] |
//! | `GT` | 51888–51890 | [`GuiTranslations::gt`], [`LanguageSelection::gt`] |
//! | `GUISWITCHLANG` | 52936–52954 | [`Language::from_gui_name`], [`LanguageSelection::switch_language`] |
//! | `GAMESWITCHLANG` | 52955–52964 | [`LanguageSelection::game_switch_lang`], [`game_language_for_choice`] |
//! | `SETLANG` | 52965–52977 | [`LanguageSelection::set_language`], [`LanguageSelection::set_ui_language`], [`LanguageSelection::load_gui_translations`] |
//! | `ADDTEXT` | 53356–53359 | [`GameTextDictionary::add_text`] |
//! | `ADDTHISTEXT` | 53360–53364 | [`GameTextDictionary::add_this_text`] |
//! | `REMOVEGUITEXT` | 53838–53851 | [`remove_gui_text`] |
//! | `ADDGUITEXT` | 53852–53874 | [`add_gui_text`] |
//! | `OBJTOLANGDICT` | 53875–53884 | [`GameTextDictionary::obj_to_lang_dict`] |
//! | `SAVETEXTTOLANGUAGEFILES` | 53885–53898 | [`save_text_to_language_files`] |
//! | `SAVELANGUAGES` | 53899–53907 | [`GameTextDictionary::save_languages_in_dir`] |
//! | `SAVELANGUAGE` | 53908–53958 | [`GameTextDictionary::save_language_file`] |
//! | `UPDATETEXT` | 54370–54379 | [`GameTextDictionary::update_text_in_file`], [`GameTextDictionary::update_text_in_language_file`], [`GameTextDictionary::update_text_in_mod_language_file`], [`GameTextDictionary::update_text_in_mod_all_languages`] |
//! | `REFRESHTRANSLIST` | 74499–74514 | [`GuiTranslations::translation_rows`] |
//! | `CREATELANGXML` | 74515–74533 | [`create_language_xml`], [`reset_language_file`] |
//! | `GUITRANSLATOR` | 74582–74710 | [`GuiTranslations::apply_control_edit`], [`GuiTranslations::update_translation_by_gui`], [`GuiTranslations::update_translation_by_old_trans`], [`GuiTranslations::upsert_translation_by_gui`], [`reset_language_file`] |
//! | `CLEANSTRING` helper | 44131–44182 | [`clean_string`], [`CleanStringMode`] |
//! | `ADDUSEDGUID` helper | 57411–57415 | `used_guids` in [`ModLanguageRead`] |
//! | `SORTER` helper | 67472–67476 | [`sort_prefix`]; callers pass the pre-composed mod root/gui directory |
//! | C# `integrateAnnoLang` / `integrateLanguage` | `CreateCache.decompiled.cs:215–237,705–722` | [`GameTextDictionary::from_game_texts_xml`], [`GameTextDictionary::read_mod_lang_text_file`] |
//!
//! Dead and non-translation functions are not ported: `_ANSITOUNICODE`
//! (44183), `_UNICODETOANSI` (44188) and `_UTF8TOANSI` (76587) are dead in
//! 5.5, and `TRANSLATEGUID` (66791) is a dead message-box wrapper.
//!
//! # Intended behaviour and deliberate bug fixes
//!
//! The recovered AutoIt has several defects. Per the project rule, they are
//! **not** reproduced; the intended behaviour is preserved and each deviation
//! is listed here:
//!
//! * **Duplicate GUI keys.** `CREATEGUITRANS` took the first `<trans>` found,
//!   and the shipped `trans_ger.xml` contains a duplicate `GUID is in use by`
//!   whose first `<trans/>` is empty, blanking the real translation. Empty
//!   translations are now ignored; among non-empty translations the first one
//!   still wins (the original first-match order, which also keeps the other
//!   real duplicate keys stable). List rows (`REFRESHTRANSLIST`) are
//!   paired per `<Item>` instead of zipping two global value lists, which
//!   mis-paired when an Item lacked `<gui>`/`<trans>`. Editing by GUI updates
//!   all matching Items, editing by old translation updates all matching
//!   translations, and a missing `<trans>` is created.
//! * **XPath interpolation.** AutoIt builds queries with string concatenation,
//!   so apostrophes or quotes in GUI strings break lookups. The Rust port
//!   matches element text directly with the tolerant DOM.
//! * **GUI fallback newlines.** `GUI_TRANSLATE` expanded literal `\n` only for
//!   dictionary hits. With English as the default and an empty `trans_eng.xml`,
//!   tooltips such as `Manual settings are NOT recommended!\nUse ...` would
//!   show a raw `\n`. The fallback now expands literal `\n` too (after
//!   stripping `<<...>>` markers), which is the only source text that uses it.
//!   Relatedly, `CREATEGUITRANS` returned `0` instead of a dictionary when the
//!   translation file had no `<gui>` entries, so an empty `trans_eng.xml`
//!   disabled marker stripping and newline expansion entirely. The Rust
//!   dictionary is always a dictionary, even when empty.
//! * **Cache duplicates and fallbacks.** `CREATELANGUAGE` kept the first line
//!   for a GUID, silently discarding later mod overrides, and split on every
//!   `->` (truncating text containing `->`). The loader now splits at the first
//!   `->`, validates numeric GUID keys, lets the last valid entry win, decodes
//!   UTF-8 (with BOM) or Windows-1252, and falls back to the original-text
//!   cache when the selected language cache is missing or empty rather than
//!   showing raw GUIDs. A missing/empty original cache is a structured error
//!   instead of `Exit`.
//! * **Cache file casing.** `CreateCache.exe` (and `modtool-anno::cache`)
//!   writes `Temp\texts_<G_LANG_NAMES>.cache` (`texts_German.cache`), while
//!   `CREATELANGUAGE` read `Temp\texts_<lower-case>.cache` and relied on NTFS
//!   case-insensitivity. [`resolve_cache_file`] resolves the language cache
//!   inside the cache directory ASCII-case-insensitively, preferring the exact
//!   canonical spelling ([`GameLanguage::canonical_cache_file_name`]), then the
//!   legacy lower-case name, then any other casing in sorted order, so reading
//!   works on case-sensitive filesystems too. `texts_original.cache` is
//!   resolved the same way; a missing language cache still falls back to the
//!   original texts.
//! * **Entities and markup.** XML entities are decoded exactly once by the
//!   tolerant DOM; the legacy extra `&amp;` → `&` replacement is removed
//!   because it corrupts text that legitimately contains `&amp;`. Game text
//!   cleanup strips `<br/>`, `<br>`, **and `<br />`** (the dominant spaced form
//!   in retail files, which the C# `Replace("<br/>","")` missed), and removes
//!   U+200B (`TXTCORRECTSTRANGEHEX`) on every path into the dictionary.
//! * **Mod language XML.** Writes are atomic and XML-safe (DOM edits for
//!   existing files, explicit escaping for generated files; UTF-8/LF for new
//!   files) and never concatenate raw text into XML. `SAVELANGUAGE` emits a
//!   deterministic `<ModOps>` file without the external BeautifyXML helper.
//!   `SAVETEXTTOLANGUAGEFILES` skipped a
//!   missing file with `ContinueLoop` without incrementing its index (an
//!   infinite loop); it now skips missing files and reports them. Duplicate
//!   GUID entries are replaced rather than appended. Existing `<ModOps>` files
//!   without a `<ModOp>` get one created instead of silently dropping the
//!   text. Existing mod files keep their original bytes, encoding and unknown
//!   content through the lossless DOM; only new/changed nodes are rewritten.
//! * **`UPDATETEXT`.** The original hard-coded `texts_german.xml` and updated
//!   nothing else, leaving the copies in other languages stale (session
//!   files are copied to twelve languages). The Rust API takes an explicit
//!   language and also offers an updates-all-existing-`texts_*.xml` variant.
//!   A GUID absent from the dictionary is a structured error instead of a
//!   null item.
//! * **Lookups.** `TEXTSFORIDS` silently dropped unknown GUIDs; it now falls
//!   back to the raw ID exactly like `TEXTFORID` (while still skipping empty
//!   results). `CLEANSTRING` (44131–44182) is ported in source order,
//!   including its dead `.xml` removal: `.` is mapped to `_` at 44146 before
//!   the `StringReplace($NAME, ".xml", "")` calls at 44150/44170, so a `.xml`
//!   suffix survives as `_xml` in every mode (`Icon.xml` becomes `icon_xml`
//!   for `$LOW = 1` and `Icon_xml` for `$LOW = 2`). This matches the parity
//!   note in `editors.rs` deviation 17. `GUI_TRANSLATE` strips the closing
//!   `>>` only when it is present (AutoIt chopped two characters from any
//!   `<<`-prefixed string).
//!   `[AssetData(GUID) Text]` placeholders are substituted per occurrence
//!   with surrounding text preserved, rather than stripping all markers and
//!   looking up the whole remainder.
//! * **Language selection.** Selection indices are validated instead of
//!   indexing past the language tables. English is the default instead of
//!   German (`$G_LANG = 1`, `$G_GAME_LANGUAGE = "german"` in `INILOAD`,
//!   55120–55121), and [`resolve_game_language_fallback`] fixes the
//!   `INILOAD` fallback (55202–55204) by falling back to English rather than
//!   German when the requested game-text file is missing.
//! * **Translator edits.** `GUITRANSLATOR` required the clicked control text
//!   to exist in `local\trans_ger.xml` before adding a translation. The
//!   backend adds a mapping for any clicked control directly, so non-German
//!   dictionaries and missing German files no longer block new entries. Empty
//!   old/new values are ignored.
//! * **`SETLANG`/`CREATELANGXML` failure handling.** Missing/invalid seed or
//!   target files return structured errors and leave existing files intact;
//!   writes are atomic, so a failure cannot delete a working translation file.
//!
//! # GUI-only remainder (not in this module)
//!
//! * `GUITRANSLATOR`'s translucent 400px window, screenshot dimming, list view,
//!   double-click/`GETUSERVALUE` input dialogs, cursor handling and
//!   `SETLANG`/redraw calls.
//! * `GUISWITCHLANG`'s `QUICKCHOICE` dialog, wait splash, `Temp\*.quick`
//!   deletion and `RELOADAPP` restart; the GUI implements language switching
//!   by rebuilding editor forms in place, while the F44 `RELOADAPP` path is
//!   handled in-process by `modtool-gui::app::run` (`AboutOutcome` /
//!   `prepare_restart`). `SETLANG`'s bitmap, HTML help and Home/Close button
//!   updates; `INILOAD`'s INI parsing.
//! * Progress dialogs (`_PROGRESSON`/`_PROGRESSSET`/`_PROGRESSOFF`) and
//!   `SHOWINFOMSG`/`CRITICALERROR` message boxes; `BEAUTIFYXML` formatting.
//! * `DOREFRESH`'s second loop (icon/input/output/region scans and status
//!   updates, 44573–44651). The text pass used by `REFRESHTEXTS`
//!   (`$DIRECT` handling and the first `DOREFRESH` loop, 44559–44572) is
//!   [`refresh_texts`].
//! * `SAVELANGUAGE`'s vehicle branch (`$APPMODE_VEHICLE`/`$LSKINS`) reads the
//!   selected skins from a GUI list view and asset files through
//!   `FILENAMEFROMID`/`_XMLGETVALUEFILE`. Callers supply those skin
//!   `(GUID, text)` pairs through [`SaveLanguageInput::extra_entries`]; the
//!   asset lookup itself is not part of this module.
//!
//! # Gaps
//!
//! * The dead encode helpers (`_ANSITOUNICODE`, `_UNICODETOANSI`,
//!   `_UTF8TOANSI`) and dead `TRANSLATEGUID` dialog are intentionally absent;
//!   text is UTF-8 in Rust and legacy XML encodings are handled at file
//!   boundaries by the tolerant DOM (cache text falls back to Windows-1252).
//! * `SAVELANGUAGE` writes the caller's text to all eleven language files,
//!   exactly like the original; it does not machine-translate user input.
//! * Game-text cache *creation* stays in `modtool-anno::cache`; this module
//!   reads those caches and game text XML, and reads/writes mod language XML.
//! * AutoIt's global working XML document (`$_XMLWORKINGFILE`, restored by
//!   `UPDATETEXT` after editing the mod file) is not modelled: every Rust
//!   function takes an explicit path and leaves no hidden current document.
//! * `$CORRFILE` (`res\text_correction_<language>.xml`, 44223–44224) is
//!   computed but never read by AutoIt or the C# tools; no correction overlay
//!   is applied and real files are used as shipped.
//! * `SAVELANGUAGES`, `ADDGUITEXT` and `REMOVEGUITEXT` use the original eleven
//!   `$G_LANGUAGE_TEXTFILES` names. The additional retail files
//!   (`texts_brazilian.xml`, `texts_portuguese.xml`) can be read with
//!   [`GameLanguage`] and are included by
//!   [`GameTextDictionary::update_text_in_all_language_files`].

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::sync::atomic::{AtomicU64, Ordering};

use modtool_core::asset_xml::{Document, NodeId, NodeKind, XmlError};
use modtool_core::path::{SafePathError, SafeRelativePath};
use thiserror::Error;

/// Lowest GUID treated as ModTool-created by `ADDGUITEXT`, `SAVELANGUAGE`,
/// `ADDUSEDGUID` and `OBJTOLANGDICT` (`$G_BASEGUIDLOWEST`, 38958).
pub const BASE_GUID_LOWEST: i64 = 1_400_000_000;

/// Directory below a mod root that holds `texts_<language>.xml`.
pub const MOD_GUI_DIR: &str = "data/config/gui";

/// The German seed file used by `CREATELANGXML` and the translator reset
/// (`$APPRES & "trans_ger.xml"`, 74518; `local\trans_ger.xml`, 74691).
pub const LEGACY_TRANSLATION_SEED: &str = "trans_ger.xml";

/// Default indent unit used when a known XML structure has no existing child
/// indentation to copy.
const TRANSLATION_INDENT_UNIT: &str = "\t";
const MOD_INDENT_UNIT: &str = "  ";

/// Directory below `$GGANNOPATH` in which `UPDATETEXT` looks for mods.
const GAME_MODS_DIR: &str = "mods";

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Structured errors for translation backend operations.
#[derive(Debug, Error)]
pub enum TranslationError {
    /// A filesystem operation failed.
    #[error("failed to access {path}: {source}")]
    Io {
        /// Path being accessed.
        path: PathBuf,
        /// Underlying I/O error.
        #[source]
        source: std::io::Error,
    },
    /// XML parsing failed (including DTD/limit refusals).
    #[error("failed to parse XML in {path}: {source}")]
    Xml {
        /// Path being parsed.
        path: PathBuf,
        /// Underlying tolerant-DOM error.
        #[source]
        source: XmlError,
    },
    /// A DOM edit failed (invalid node/name, cycle, ...).
    #[error("failed to edit XML in {path}: {source}")]
    XmlEdit {
        /// Path of the document being edited.
        path: PathBuf,
        /// Underlying DOM error.
        #[source]
        source: XmlError,
    },
    /// A required file or seed does not exist.
    #[error("required file is missing: {0}")]
    MissingFile(PathBuf),
    /// `texts_original.cache` is missing (`CREATELANGUAGE` used to `Exit`).
    #[error("text cache is missing: {0}")]
    MissingTextCache(PathBuf),
    /// `texts_original.cache` is empty (`CREATELANGUAGE` used to `Exit`).
    #[error("text cache is empty: {0}")]
    EmptyTextCache(PathBuf),
    /// The document root is not the element required by the operation.
    #[error("expected XML root <{expected}> in {path}, found {found:?}")]
    UnexpectedRoot {
        /// Path of the document.
        path: PathBuf,
        /// Expected root name.
        expected: &'static str,
        /// Actual root name, or `None` when the document has no root.
        found: Option<String>,
    },
    /// A game language name would not be safe as a filename component.
    #[error("invalid game language {0:?}")]
    InvalidGameLanguage(String),
    /// A flexible language string did not match any supported language.
    #[error("invalid language value {0:?}")]
    InvalidLanguage(String),
    /// A 0-based language selection index is out of range.
    #[error("invalid language selection {0:?}")]
    InvalidLanguageSelection(String),
    /// A mod folder supplied for a game-relative path is unsafe.
    #[error("invalid relative mod path {mod_folder:?}: {source}")]
    UnsafeModPath {
        /// Rejected mod folder string.
        mod_folder: String,
        /// Reason from [`SafeRelativePath`].
        #[source]
        source: SafePathError,
    },
    /// The dictionary has no entry for the GUID being updated.
    #[error("guid {0:?} has no text in the dictionary")]
    MissingDictionaryEntry(String),
    /// The translation seed contains no `<gui>` values, so it cannot seed a file.
    #[error("translation seed has no GUI entries: {0}")]
    EmptySeed(PathBuf),
}

fn io_error(path: &Path, source: std::io::Error) -> TranslationError {
    TranslationError::Io {
        path: path.to_path_buf(),
        source,
    }
}

fn xml_edit(path: &Path, source: XmlError) -> TranslationError {
    TranslationError::XmlEdit {
        path: path.to_path_buf(),
        source,
    }
}

// ---------------------------------------------------------------------------
// Languages
// ---------------------------------------------------------------------------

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

    /// Legacy lower-case `texts_<name>.cache` name (`CREATELANGUAGE`, 44247).
    ///
    /// AutoIt built this name from the lower-case `$G_GAME_LANGUAGE` and relied
    /// on NTFS case-insensitivity because `CreateCache.exe` writes the
    /// `$G_LANG_NAMES` casing (`texts_German.cache`). Prefer
    /// [`canonical_cache_file_name`](Self::canonical_cache_file_name) for the
    /// actual output name and [`resolve_cache_file`] for reading caches on
    /// case-sensitive filesystems.
    pub fn cache_file_name(&self) -> String {
        format!("texts_{}.cache", self.0)
    }

    /// Canonical `$G_LANG_NAMES` spelling (`"german"` → `"German"`), or `None`
    /// for additional retail languages such as `brazilian`.
    pub fn canonical_name(&self) -> Option<&'static str> {
        Language::from_game_language(&self.0).map(Language::gui_name)
    }

    /// Cache file name written by `CreateCache.exe` and
    /// `modtool-anno::cache::editor_cache_file_names`:
    /// `texts_<Canonical>.cache` for the eleven known game languages
    /// (`texts_German.cache`) and `texts_<lower-case>.cache` for additional
    /// retail languages (`texts_brazilian.cache`).
    pub fn canonical_cache_file_name(&self) -> String {
        match self.canonical_name() {
            Some(name) => format!("texts_{name}.cache"),
            None => self.cache_file_name(),
        }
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

/// The `GAMESWITCHLANG` backend: map a 0-based choice index to the lower-case
/// game language name.
pub fn game_language_for_choice(index: usize) -> Result<GameLanguage, TranslationError> {
    Language::from_index(index)
        .map(Language::game_language)
        .ok_or_else(|| TranslationError::InvalidLanguageSelection(index.to_string()))
}

/// Find a cache file in `cache_dir`, preferring the exact spellings in
/// `preferred` (in order) and falling back to the first ASCII-case-insensitive
/// match in sorted file-name order. Only regular files are considered; the
/// returned path carries the actual on-disk spelling.
fn resolve_cache_file_ascii_case(cache_dir: &Path, preferred: &[&str]) -> Option<PathBuf> {
    let entries = fs::read_dir(cache_dir).ok()?;
    let mut names: Vec<String> = entries
        .filter_map(Result::ok)
        .filter(|entry| entry.path().is_file())
        .filter_map(|entry| entry.file_name().into_string().ok())
        .collect();
    for wanted in preferred {
        if let Some(name) = names.iter().find(|name| name.as_str() == *wanted) {
            return Some(cache_dir.join(name));
        }
    }
    let wanted = preferred.first()?;
    names.retain(|name| name.eq_ignore_ascii_case(wanted));
    names.sort();
    names.first().map(|name| cache_dir.join(name))
}

/// Resolve the language text cache `texts_<language>.cache` in `cache_dir`
/// ignoring ASCII case.
///
/// `modtool-anno::cache` (like `CreateCache.exe`) writes the `$G_LANG_NAMES`
/// spelling (`Temp/texts_German.cache`), whereas AutoIt's `CREATELANGUAGE`
/// (44247) read the lower-case `texts_<game language>.cache` and relied on
/// NTFS case-insensitivity. This lookup works on case-sensitive filesystems
/// too:
///
/// 1. the exact canonical spelling (`texts_German.cache`) wins;
/// 2. the legacy lower-case spelling (`texts_german.cache`) is accepted;
/// 3. otherwise the first ASCII-case-insensitive match in sorted file-name
///    order is returned.
///
/// Only regular files are considered; the returned path carries the actual
/// on-disk spelling. `None` means the directory is missing/unreadable or has no
/// matching cache file (the caller then falls back to the original texts).
pub fn resolve_cache_file(cache_dir: &Path, game_language: &GameLanguage) -> Option<PathBuf> {
    let canonical = game_language.canonical_cache_file_name();
    let legacy = game_language.cache_file_name();
    resolve_cache_file_ascii_case(cache_dir, &[&canonical, &legacy])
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

// ---------------------------------------------------------------------------
// Text cleanup helpers
// ---------------------------------------------------------------------------

/// Port of `TXTCORRECTSTRANGEHEX` (44215–44219): remove zero-width spaces
/// (UTF-8 `E2 80 8B`, U+200B) from text. German retail texts contain 2,167 of
/// them inside ordinary words.
pub fn txt_correct_strange_hex(text: &str) -> String {
    text.replace('\u{200B}', "")
}

/// Remove line-break markup from decoded game text.
///
/// The C# cache tools only replaced the exact strings `<br/>` and `<br>`.
/// Retail English/German files escape `<br />` (with a space) in 1,445 entries
/// as `&lt;br /&gt;`, which the original cleanup missed. This helper removes
/// `<br>`, `<br/>`, `<br />` and whitespace/case variants. The tolerant DOM
/// has already decoded entities, so escaped tags are seen in their literal
/// form here.
pub fn strip_br_markup(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut output = String::with_capacity(text.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'<'
            && let Some(end) = br_tag_end(bytes, index)
        {
            index = end;
            continue;
        }
        let character = text[index..]
            .chars()
            .next()
            .expect("index always lies on a UTF-8 character boundary");
        output.push(character);
        index += character.len_utf8();
    }
    output
}

/// End offset of a `<br>`-like tag starting at `start`, if one is present.
fn br_tag_end(bytes: &[u8], start: usize) -> Option<usize> {
    let mut index = start + 1;
    if index + 1 >= bytes.len() {
        return None;
    }
    if !bytes[index].eq_ignore_ascii_case(&b'b') {
        return None;
    }
    index += 1;
    if !bytes[index].eq_ignore_ascii_case(&b'r') {
        return None;
    }
    index += 1;
    while index < bytes.len() && bytes[index].is_ascii_whitespace() {
        index += 1;
    }
    if index < bytes.len() && bytes[index] == b'/' {
        index += 1;
    }
    while index < bytes.len() && bytes[index].is_ascii_whitespace() {
        index += 1;
    }
    if index < bytes.len() && bytes[index] == b'>' {
        Some(index + 1)
    } else {
        None
    }
}

/// Cleanup applied whenever game text enters the dictionary: strip line-break
/// markup and zero-width spaces. C# `integrateAnnoLang`/`integrateLanguage`
/// stripped `<br/>`/`<br>` and AutoIt's `TXTCORRECTSTRANGEHEX` removed U+200B;
/// this single helper does both, including the `<br />` form the C# missed.
pub fn clean_game_text(text: &str) -> String {
    txt_correct_strange_hex(&strip_br_markup(text))
}

/// `$CLEAN` / `$LOW` modes of `CLEANSTRING` (44131–44182).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CleanStringMode {
    /// `$LOW = 1` (the default): filename mode — generic punctuation table,
    /// spaces to `_`, umlaut/`é` transliteration, lower-case and every
    /// character outside `[0-9a-z_]` mapped to `_`. Because `.` becomes `_`
    /// in the generic table, a `.xml` suffix becomes `_xml` (AutoIt's later
    /// `.xml` removal can never match).
    Lower,
    /// `$LOW = 2`: generic punctuation table and umlaut/`é` transliteration;
    /// keeps case, spaces and all other remaining characters. Like
    /// [`Self::Lower`], `.xml` becomes `_xml` because the source's `.xml`
    /// removal is dead.
    KeepCase,
    /// Any other `$LOW` (notably `$LOW = 0`): only the generic punctuation
    /// table (delete `| ? \ „ “ " * ' < = > : ,`; `/` → `-`; `@` and `.` →
    /// `_`). No space, umlaut, case or ASCII sanitisation is applied.
    Other,
}

/// Port of `CLEANSTRING` (44131–44182), used by `TEXTFORID` when `$CLEAN` is
/// non-zero and by mod/icon naming elsewhere.
///
/// The replacement order follows the AutoIt source exactly:
///
/// 1. the unconditional table at 44132–44147 (`| ? \ „ “ " * ' < = > : ,`
///    are deleted; `/` → `-`; `@` and `.` → `_`);
/// 2. for [`CleanStringMode::Lower`] (`$LOW = 1`): space → `_`, the dead
///    `.xml` removal (44150), umlaut/`é` transliteration, lower-case and the
///    ASCII sanitisation loop (44160–44168, everything outside `[0-9A-Za-z_]`
///    becomes `_`);
/// 3. for [`CleanStringMode::KeepCase`] (`$LOW = 2`): the dead `.xml` removal
///    (44170) and umlaut/`é` transliteration only;
/// 4. for [`CleanStringMode::Other`]: nothing further.
///
/// Because `.` is mapped to `_` in step 1, a trailing `.xml` is kept as
/// `_xml` in every mode (`"Icon.xml"` → `"icon_xml"` / `"Icon_xml"` /
/// `"Icon_xml"`). This is the original behaviour; `editors.rs` deviation 17
/// documents the same parity choice.
pub fn clean_string(name: &str, mode: CleanStringMode) -> String {
    let mut value = name.to_owned();
    for (from, to) in [
        ("|", ""),
        ("?", ""),
        ("\\", ""),
        ("/", "-"),
        ("„", ""),
        ("“", ""),
        ("\"", ""),
        ("*", ""),
        ("'", ""),
        ("<", ""),
        ("=", ""),
        (">", ""),
        (":", ""),
        ("@", "_"),
        (".", "_"),
        (",", ""),
    ] {
        value = value.replace(from, to);
    }
    match mode {
        CleanStringMode::Lower => {
            value = value.replace(' ', "_");
            // AutoIt still calls StringReplace(..., ".xml", "") here (44150),
            // but the `.` → `_` mapping at 44146 already ran, so it cannot
            // match. Kept for source order/completeness; `.xml` stays `_xml`.
            value = value.replace(".xml", "");
            for (from, to) in [
                ("Ä", "Ae"),
                ("Ü", "Ue"),
                ("Ö", "Oe"),
                ("ä", "ae"),
                ("ü", "ue"),
                ("ö", "oe"),
                ("ß", "ss"),
                ("é", "e"),
            ] {
                value = value.replace(from, to);
            }
            value = value.to_lowercase();
            value = value
                .chars()
                .map(|character| {
                    let code = character as u32;
                    // AutoIt mapped everything outside [0-9A-Za-z] to '_';
                    // 95 is already '_', so the original 91..=96 check can
                    // be expressed as an explicit invalid-range test.
                    if !(48..=122).contains(&code) || (91..=96).contains(&code) {
                        '_'
                    } else {
                        character
                    }
                })
                .collect();
        }
        CleanStringMode::KeepCase => {
            // Dead in the source for the same reason as in `Lower` (44170).
            value = value.replace(".xml", "");
            for (from, to) in [
                ("Ä", "Ae"),
                ("Ü", "Ue"),
                ("Ö", "Oe"),
                ("ä", "ae"),
                ("ü", "ue"),
                ("ö", "oe"),
                ("ß", "ss"),
                ("é", "e"),
            ] {
                value = value.replace(from, to);
            }
        }
        CleanStringMode::Other => {}
    }
    value
}

// ---------------------------------------------------------------------------
// Small ordered map (Scripting.Dictionary replacement/append semantics)
// ---------------------------------------------------------------------------

/// Insertion-ordered string map with `DICTREPLACE` semantics: replacing an
/// existing key removes it and appends the new value at the end, matching
/// `Scripting.Dictionary.Remove` + `Add`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct OrderedTextMap {
    entries: Vec<(String, String)>,
    index: HashMap<String, usize>,
}

impl OrderedTextMap {
    fn new() -> Self {
        Self::default()
    }

    fn len(&self) -> usize {
        self.entries.len()
    }

    fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    fn get(&self, key: &str) -> Option<&str> {
        self.index
            .get(key)
            .map(|&position| self.entries[position].1.as_str())
    }

    fn contains_key(&self, key: &str) -> bool {
        self.index.contains_key(key)
    }

    /// Insert only when the key is not present (first non-empty value wins).
    fn insert_if_absent(&mut self, key: &str, value: &str) -> bool {
        if self.index.contains_key(key) {
            return false;
        }
        self.replace(key, value);
        true
    }

    fn replace(&mut self, key: &str, value: &str) {
        if let Some(position) = self.index.remove(key) {
            self.entries.remove(position);
            for (offset, entry) in self.entries.iter().enumerate().skip(position) {
                self.index.insert(entry.0.clone(), offset);
            }
        }
        let position = self.entries.len();
        self.entries.push((key.to_owned(), value.to_owned()));
        self.index.insert(key.to_owned(), position);
    }
}

// ---------------------------------------------------------------------------
// Generic XML / file helpers
// ---------------------------------------------------------------------------

/// Escape character data for generated XML files (semantic text -> markup).
fn escape_xml_text(value: &str) -> String {
    let mut output = String::with_capacity(value.len());
    for character in value.chars() {
        match character {
            '&' => output.push_str("&amp;"),
            '<' => output.push_str("&lt;"),
            '>' => output.push_str("&gt;"),
            // Escape CR so XML parser newline normalization does not turn a
            // caller-supplied CRLF/CR into LF on the next read.
            '\r' => output.push_str("&#13;"),
            other => output.push(other),
        }
    }
    output
}

/// Read a required file, mapping a missing file to [`TranslationError::MissingFile`].
fn read_required_bytes(path: &Path) -> Result<Vec<u8>, TranslationError> {
    match fs::read(path) {
        Ok(bytes) => Ok(bytes),
        Err(source) if source.kind() == std::io::ErrorKind::NotFound => {
            Err(TranslationError::MissingFile(path.to_path_buf()))
        }
        Err(source) => Err(io_error(path, source)),
    }
}

fn parse_document_bytes(path: &Path, bytes: &[u8]) -> Result<Document, TranslationError> {
    Document::parse_bytes(bytes).map_err(|source| TranslationError::Xml {
        path: path.to_path_buf(),
        source,
    })
}

/// Read and parse an XML file with the tolerant DOM; a missing file is an error.
fn read_document(path: &Path) -> Result<Document, TranslationError> {
    let bytes = read_required_bytes(path)?;
    parse_document_bytes(path, &bytes)
}

/// Write bytes atomically: temp file in the destination directory, then rename.
fn write_bytes(path: &Path, bytes: &[u8]) -> Result<(), TranslationError> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|source| io_error(parent, source))?;
    }
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let file_name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "translation".to_owned());
    let temp_path = parent.join(format!(
        ".{file_name}.tmp-{}-{}",
        std::process::id(),
        TEMP_COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    if let Err(source) = fs::write(&temp_path, bytes) {
        let _ = fs::remove_file(&temp_path);
        return Err(io_error(&temp_path, source));
    }
    if let Err(source) = fs::rename(&temp_path, path) {
        let _ = fs::remove_file(&temp_path);
        return Err(io_error(path, source));
    }
    Ok(())
}

fn write_text(path: &Path, text: &str) -> Result<(), TranslationError> {
    write_bytes(path, text.as_bytes())
}

/// Text content of an element/node (entities decoded by the DOM).
fn text_of(document: &Document, node: NodeId) -> String {
    document
        .text_content(node)
        .map(|text| text.into_owned())
        .unwrap_or_default()
}

/// Owned content of a whitespace-only text node.
fn whitespace_text(document: &Document, node: NodeId) -> Option<String> {
    if document.node_kind(node) != Some(NodeKind::Text) {
        return None;
    }
    let text = text_of(document, node);
    text.chars().all(char::is_whitespace).then_some(text)
}

/// Append `child` to `parent` while keeping simple element-only XML readable.
///
/// The tolerant DOM normally preserves existing whitespace and serializes new
/// nodes compactly. To keep generated/edited language files readable, this
/// inserts a newline + copied child indentation before `child` (and a closing
/// newline when the parent previously had no children). Files with mixed
/// content are left to plain DOM serialization.
fn append_pretty_child(
    document: &mut Document,
    parent: NodeId,
    child: NodeId,
    default_indent_unit: &str,
) -> Result<(), XmlError> {
    let has_non_whitespace_text = document.children(parent).any(|node| {
        document.node_kind(node) == Some(NodeKind::Text)
            && document
                .text_content(node)
                .is_some_and(|text| !text.chars().all(char::is_whitespace))
    });
    if has_non_whitespace_text {
        return document.append_child(parent, child);
    }

    let parent_indent = document
        .prev_sibling(parent)
        .and_then(|previous| whitespace_text(document, previous))
        .and_then(|whitespace| {
            whitespace
                .rfind('\n')
                .map(|index| whitespace[index + 1..].to_owned())
        })
        .unwrap_or_default();

    let element_children: Vec<NodeId> = document.child_elements(parent).collect();
    let existing_child_indent = element_children.iter().find_map(|&element| {
        let previous = document.prev_sibling(element)?;
        let whitespace = whitespace_text(document, previous)?;
        let index = whitespace.rfind('\n')?;
        Some(whitespace[index + 1..].to_owned())
    });
    let child_indent =
        existing_child_indent.unwrap_or_else(|| format!("{parent_indent}{default_indent_unit}"));

    let trailing_whitespace = document
        .last_child(parent)
        .filter(|&last| whitespace_text(document, last).is_some_and(|text| text.contains('\n')));

    let leading = document.new_text(&format!("\n{child_indent}"));
    if let Some(trailing) = trailing_whitespace {
        document.insert_before(parent, trailing, leading)?;
        document.insert_before(parent, trailing, child)?;
    } else {
        document.append_child(parent, leading)?;
        document.append_child(parent, child)?;
        let closing = document.new_text(&format!("\n{parent_indent}"));
        document.append_child(parent, closing)?;
    }
    Ok(())
}

/// Remove an element together with the whitespace that indents it, so deleted
/// list entries do not leave blank lines behind.
fn remove_node_tidy(document: &mut Document, node: NodeId) -> Result<(), XmlError> {
    if let Some(previous) = document.prev_sibling(node)
        && whitespace_text(document, previous).is_some_and(|text| text.contains('\n'))
    {
        document.remove(previous)?;
    }
    document.remove(node)
}

fn require_root(
    document: &Document,
    path: &Path,
    expected: &'static str,
) -> Result<NodeId, TranslationError> {
    match document.root_element() {
        Some(root) if document.name(root) == Some(expected) => Ok(root),
        Some(root) => Err(TranslationError::UnexpectedRoot {
            path: path.to_path_buf(),
            expected,
            found: document.name(root).map(str::to_owned),
        }),
        None => Err(TranslationError::UnexpectedRoot {
            path: path.to_path_buf(),
            expected,
            found: None,
        }),
    }
}

/// All `<Item>` elements, including a root named `Item` if present.
fn translation_items(document: &Document) -> Vec<NodeId> {
    let mut items = Vec::new();
    if let Some(root) = document.root_element()
        && document.name(root) == Some("Item")
    {
        items.push(root);
    }
    items.extend(document.descendants_named(document.root(), "Item"));
    items
}

/// Non-empty direct `<gui>` values of every `<Item>`, in document order.
fn collect_gui_values(document: &Document) -> Vec<String> {
    let mut values = Vec::new();
    for item in translation_items(document) {
        for gui in document.children_named(item, "gui") {
            let value = text_of(document, gui);
            if !value.is_empty() {
                values.push(value);
            }
        }
    }
    values
}

/// Effective GUI dictionary for `CREATEGUITRANS`: empty translations are
/// ignored and, for duplicate GUI keys, the first non-empty translation wins
/// (preserving AutoIt's first-match order while fixing blank entries such as
/// the shipped `GUID is in use by`).
fn build_gui_entries(document: &Document) -> OrderedTextMap {
    let mut entries = OrderedTextMap::new();
    for item in translation_items(document) {
        let mut guis = Vec::new();
        for gui in document.children_named(item, "gui") {
            let value = text_of(document, gui);
            if !value.is_empty() {
                guis.push(value);
            }
        }
        if guis.is_empty() {
            continue;
        }
        let translation = document
            .children_named(item, "trans")
            .map(|trans| text_of(document, trans))
            .find(|translation| !translation.is_empty());
        let Some(translation) = translation else {
            continue;
        };
        for gui in guis {
            entries.insert_if_absent(&gui, &translation);
        }
    }
    entries
}

/// Rows behind `REFRESHTRANSLIST`, paired per `<Item>` instead of zipping the
/// two global `//Item/gui` and `//Item/trans` lists.
fn build_gui_rows(document: &Document) -> Vec<(String, String)> {
    let mut rows = Vec::new();
    for item in translation_items(document) {
        let mut guis = Vec::new();
        for gui in document.children_named(item, "gui") {
            let value = text_of(document, gui);
            if !value.is_empty() {
                guis.push(value);
            }
        }
        let translation = document
            .children_named(item, "trans")
            .map(|trans| text_of(document, trans))
            .find(|translation| !translation.is_empty());
        if guis.is_empty() {
            if let Some(translation) = translation {
                rows.push((String::new(), translation));
            }
        } else {
            let translation = translation.unwrap_or_default();
            for gui in guis {
                rows.push((gui.clone(), translation.clone()));
            }
        }
    }
    rows
}

/// Build a detached `<Item><gui>..</gui><trans>..</trans></Item>`.
fn build_translation_item(
    document: &mut Document,
    gui: &str,
    translation: &str,
) -> Result<NodeId, XmlError> {
    let item = document.new_element("Item")?;
    let gui_node = document.new_element("gui")?;
    document.set_text_content(gui_node, gui)?;
    document.append_child(item, gui_node)?;
    let trans_node = document.new_element("trans")?;
    document.set_text_content(trans_node, translation)?;
    document.append_child(item, trans_node)?;
    Ok(item)
}

fn render_empty_translations() -> String {
    "<?xml version=\"1.0\"?>\n<Translations>\n</Translations>\n".to_owned()
}

/// Fresh `<Translations>` file where every seed GUI string maps to itself.
fn render_translations_from_guis(guis: &[String]) -> String {
    let mut output = String::from("<?xml version=\"1.0\"?>\n<Translations>\n");
    for gui in guis {
        output.push_str("\t<Item>\n\t\t<gui>");
        output.push_str(&escape_xml_text(gui));
        output.push_str("</gui>\n\t\t<trans>");
        output.push_str(&escape_xml_text(gui));
        output.push_str("</trans>\n\t</Item>\n");
    }
    output.push_str("</Translations>\n");
    output
}

/// True when a `<Translations>` root has no element content or comments yet.
fn is_bare_translations(document: &Document, root: NodeId) -> bool {
    document.children(root).all(|child| {
        document.node_kind(child) == Some(NodeKind::Text)
            && document
                .text_content(child)
                .is_some_and(|text| text.chars().all(char::is_whitespace))
    })
}

fn read_deduplicated_seed_guis(seed: &Path) -> Result<Vec<String>, TranslationError> {
    let document = read_document(seed)?;
    let mut seen = HashSet::new();
    let mut guis = Vec::new();
    for gui in collect_gui_values(&document) {
        if seen.insert(gui.clone()) {
            guis.push(gui);
        }
    }
    if guis.is_empty() {
        return Err(TranslationError::EmptySeed(seed.to_path_buf()));
    }
    Ok(guis)
}

// ---------------------------------------------------------------------------
// GUI translation dictionary: CREATEGUITRANS, GUI_TRANSLATE, GT,
// REFRESHTRANSLIST, CREATELANGXML and the GUITRANSLATOR backend
// ---------------------------------------------------------------------------

/// Backend of `CREATEGUITRANS` (44195–44214): the GUI translation dictionary
/// plus the loaded document used by `REFRESHTRANSLIST` and the translator.
#[derive(Debug, Clone)]
pub struct GuiTranslations {
    path: PathBuf,
    document: Document,
    entries: OrderedTextMap,
}

/// Result of [`GuiTranslations::upsert_translation_by_gui`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpsertOutcome {
    /// A new `<Item>` was appended.
    Added,
    /// Existing `<Item>`s were updated (count).
    Updated(usize),
}

/// Backend of a single `GUITRANSLATOR` control-click edit (74582–74710).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlEditOutcome {
    /// Old or new text was empty; the original `NOTEMPTY($NEW)` guard ignored it.
    EmptyInput,
    /// Translation nodes whose value equalled the clicked display text were
    /// updated.
    UpdatedByTranslation(usize),
    /// Items whose GUI key matched the clicked text were updated.
    UpdatedByGui(usize),
    /// A new translation item was added for an untranslated control.
    Added,
}

impl GuiTranslations {
    /// `CREATEGUITRANS` (44195–44214): load `local\trans_<suffix>.xml`.
    ///
    /// If the file does not exist, an empty `<Translations>` file is created
    /// (as `_XMLCREATEFILE($FNAME, "Translations")` did). Existing files are
    /// parsed with the tolerant DOM; a file that cannot be parsed (for example
    /// a DTD refusal) is **not** overwritten and returns a structured error.
    /// A document whose root is not `<Translations>` is also an error.
    pub fn load_or_create(path: &Path) -> Result<Self, TranslationError> {
        if path.exists() {
            return Self::load(path);
        }
        write_text(path, &render_empty_translations())?;
        Self::load(path)
    }

    /// Open an existing GUI translation file without creating it.
    pub fn load(path: &Path) -> Result<Self, TranslationError> {
        let bytes = read_required_bytes(path)?;
        let document = parse_document_bytes(path, &bytes)?;
        require_root(&document, path, "Translations")?;
        let entries = build_gui_entries(&document);
        Ok(Self {
            path: path.to_path_buf(),
            document,
            entries,
        })
    }

    /// Path this dictionary was loaded from.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Number of effective GUI translation entries (non-empty translations).
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// True when no non-empty translation is loaded.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// True when the effective dictionary contains `key`.
    pub fn contains_key(&self, key: &str) -> bool {
        self.entries.contains_key(key)
    }

    /// Effective translation for `key`, if any.
    pub fn get(&self, key: &str) -> Option<&str> {
        self.entries.get(key)
    }

    /// Port of `GUI_TRANSLATE` (51879–51887).
    ///
    /// * A mapped key returns its translation with literal `\n` expanded to
    ///   CRLF.
    /// * An unmapped string beginning with `<<` loses that prefix and, when
    ///   present, its closing `>>` marker. (Fix: AutoIt unconditionally removed
    ///   two trailing characters, even without a closing marker.) Literal `\n`
    ///   in the fallback is expanded as well: with English as the default and
    ///   no English dictionary, `GUI_TRANSLATE` would otherwise show raw `\n`
    ///   in tooltips that use it as a line-break encoding.
    /// * Otherwise the input is returned with only the marker and newline
    ///   handling above.
    pub fn translate(&self, text: &str) -> String {
        if let Some(translated) = self.entries.get(text) {
            return translated.replace("\\n", "\r\n");
        }
        let mut value = text;
        if let Some(rest) = value.strip_prefix("<<") {
            value = rest.strip_suffix(">>").unwrap_or(rest);
        }
        value.replace("\\n", "\r\n")
    }

    /// Port of `GT` (51888–51890).
    pub fn gt(&self, text: &str) -> String {
        self.translate(text)
    }

    /// Backend of `REFRESHTRANSLIST` (74499–74514): GUI/translation rows in
    /// document order. Items missing `<trans>` show an empty translation;
    /// translation-only Items are retained with an empty GUI column.
    pub fn translation_rows(&self) -> Vec<(String, String)> {
        build_gui_rows(&self.document)
    }

    /// Re-read the file from disk (e.g. after a reset or external edit).
    pub fn reload(&mut self) -> Result<(), TranslationError> {
        *self = Self::load(&self.path)?;
        Ok(())
    }

    fn persist(&mut self) -> Result<(), TranslationError> {
        write_bytes(&self.path, &self.document.to_bytes())?;
        self.entries = build_gui_entries(&self.document);
        Ok(())
    }

    /// Update every `<Item>` whose `<gui>` equals `gui` (creating a `<trans>`
    /// where missing) and persist. Returns the number of updated Items.
    ///
    /// Used by the translator's list double-click path
    /// (`_XMLUPDATEFIELD("//Item[gui=…]/trans", $NEW)`, 74641) and by the
    /// control-click GUI branch. Unlike AutoIt, all duplicate Items are
    /// updated so the effective mapping cannot silently stay stale.
    pub fn update_translation_by_gui(
        &mut self,
        gui: &str,
        new_translation: &str,
    ) -> Result<usize, TranslationError> {
        if gui.is_empty() {
            return Ok(0);
        }
        let matching_items: Vec<NodeId> = {
            let document = &self.document;
            translation_items(document)
                .into_iter()
                .filter(|&item| {
                    document
                        .children_named(item, "gui")
                        .any(|node| text_of(document, node) == gui)
                })
                .collect()
        };
        let path = self.path.clone();
        let mut updated = 0;
        for item in matching_items {
            let trans_nodes: Vec<NodeId> = self.document.children_named(item, "trans").collect();
            if trans_nodes.is_empty() {
                let trans = self
                    .document
                    .new_element("trans")
                    .map_err(|source| xml_edit(&path, source))?;
                self.document
                    .set_text_content(trans, new_translation)
                    .map_err(|source| xml_edit(&path, source))?;
                append_pretty_child(&mut self.document, item, trans, TRANSLATION_INDENT_UNIT)
                    .map_err(|source| xml_edit(&path, source))?;
            } else {
                for node in trans_nodes {
                    self.document
                        .set_text_content(node, new_translation)
                        .map_err(|source| xml_edit(&path, source))?;
                }
            }
            updated += 1;
        }
        if updated > 0 {
            self.persist()?;
        }
        Ok(updated)
    }

    /// Update every `<trans>` under an `<Item>` whose current value equals
    /// `old_translation` (the `_XMLUPDATEFIELD("//Item[trans=…]/trans", $NEW)`
    /// branch of `GUITRANSLATOR`, 74679). Returns the number of updated nodes.
    pub fn update_translation_by_old_trans(
        &mut self,
        old_translation: &str,
        new_translation: &str,
    ) -> Result<usize, TranslationError> {
        if old_translation.is_empty() {
            return Ok(0);
        }
        let matching: Vec<NodeId> = {
            let document = &self.document;
            let mut nodes = Vec::new();
            for item in translation_items(document) {
                for trans in document.children_named(item, "trans") {
                    if text_of(document, trans) == old_translation {
                        nodes.push(trans);
                    }
                }
            }
            nodes
        };
        let path = self.path.clone();
        for &node in &matching {
            self.document
                .set_text_content(node, new_translation)
                .map_err(|source| xml_edit(&path, source))?;
        }
        if !matching.is_empty() {
            self.persist()?;
        }
        Ok(matching.len())
    }

    /// Update an existing GUI key or append a new `<Item>` for it.
    pub fn upsert_translation_by_gui(
        &mut self,
        gui: &str,
        new_translation: &str,
    ) -> Result<UpsertOutcome, TranslationError> {
        if gui.is_empty() {
            return Ok(UpsertOutcome::Updated(0));
        }
        let existing = {
            let document = &self.document;
            translation_items(document).into_iter().any(|item| {
                document
                    .children_named(item, "gui")
                    .any(|node| text_of(document, node) == gui)
            })
        };
        if existing {
            let count = self.update_translation_by_gui(gui, new_translation)?;
            return Ok(UpsertOutcome::Updated(count));
        }
        let path = self.path.clone();
        let root = require_root(&self.document, &path, "Translations")?;
        let item = build_translation_item(&mut self.document, gui, new_translation)
            .map_err(|source| xml_edit(&path, source))?;
        append_pretty_child(&mut self.document, root, item, TRANSLATION_INDENT_UNIT)
            .map_err(|source| xml_edit(&path, source))?;
        self.persist()?;
        Ok(UpsertOutcome::Added)
    }

    /// Backend of a `GUITRANSLATOR` control click.
    ///
    /// Follows the original branch order: update an Item whose displayed
    /// translation matches `old_text`; otherwise update Items whose GUI key
    /// matches; otherwise append a new mapping `old_text -> new_text`.
    ///
    /// Unlike AutoIt, the last branch does not require `old_text` to exist in
    /// `local\trans_ger.xml`; a clicked control is always a valid GUI key, so
    /// non-German dictionaries and a missing German file cannot block new
    /// translations. Empty old/new text is ignored (`NOTEMPTY($NEW)` guard).
    pub fn apply_control_edit(
        &mut self,
        old_text: &str,
        new_text: &str,
    ) -> Result<ControlEditOutcome, TranslationError> {
        if old_text.is_empty() || new_text.is_empty() {
            return Ok(ControlEditOutcome::EmptyInput);
        }
        let by_translation = self.update_translation_by_old_trans(old_text, new_text)?;
        if by_translation > 0 {
            return Ok(ControlEditOutcome::UpdatedByTranslation(by_translation));
        }
        let by_gui = self.update_translation_by_gui(old_text, new_text)?;
        if by_gui > 0 {
            return Ok(ControlEditOutcome::UpdatedByGui(by_gui));
        }
        match self.upsert_translation_by_gui(old_text, new_text)? {
            UpsertOutcome::Added => Ok(ControlEditOutcome::Added),
            UpsertOutcome::Updated(count) => Ok(ControlEditOutcome::UpdatedByGui(count)),
        }
    }
}

/// Port of `GUI_TRANSLATE` when `$ODICTTRANS` may still be `0` (before
/// `CREATEGUITRANS`): without a dictionary the text is returned unchanged.
pub fn gui_translate(dictionary: Option<&GuiTranslations>, text: &str) -> String {
    match dictionary {
        Some(dictionary) => dictionary.translate(text),
        None => text.to_owned(),
    }
}

/// Report from [`create_language_xml`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CreateLanguageXmlReport {
    /// True when the target file did not exist and was created.
    pub created: bool,
    /// Number of `<Item>` entries appended.
    pub added: usize,
    /// Seed GUI entries already present in the target.
    pub already_present: usize,
    /// Distinct GUI entries read from the seed.
    pub seed_gui_entries: usize,
}

/// Port of `CREATELANGXML` (74515–74533): create/complete a GUI translation
/// file from the German seed's `//Item/gui` values.
///
/// Every missing GUI string is appended as `<Item><gui>X</gui><trans>X</trans></Item>`.
/// Existing entries, comments and unknown content are preserved. A missing
/// target is created; a missing or empty seed, or a target whose root is not
/// `<Translations>`, is a structured error. Unlike AutoIt, the target is
/// never deleted first and a failed seed read cannot destroy an existing file.
pub fn create_language_xml(
    target: &Path,
    seed: &Path,
) -> Result<CreateLanguageXmlReport, TranslationError> {
    let seed_document = read_document(seed)?;
    let mut seen = HashSet::new();
    let mut seed_guis = Vec::new();
    for gui in collect_gui_values(&seed_document) {
        if seen.insert(gui.clone()) {
            seed_guis.push(gui);
        }
    }
    if seed_guis.is_empty() {
        return Err(TranslationError::EmptySeed(seed.to_path_buf()));
    }
    let seed_gui_entries = seed_guis.len();

    if !target.exists() {
        write_text(target, &render_translations_from_guis(&seed_guis))?;
        return Ok(CreateLanguageXmlReport {
            created: true,
            added: seed_gui_entries,
            already_present: 0,
            seed_gui_entries,
        });
    }

    let target_bytes = read_required_bytes(target)?;
    let mut document = parse_document_bytes(target, &target_bytes)?;
    let root = require_root(&document, target, "Translations")?;
    if is_bare_translations(&document, root) {
        write_text(target, &render_translations_from_guis(&seed_guis))?;
        return Ok(CreateLanguageXmlReport {
            created: false,
            added: seed_gui_entries,
            already_present: 0,
            seed_gui_entries,
        });
    }

    let existing: HashSet<String> = collect_gui_values(&document).into_iter().collect();
    let missing: Vec<String> = seed_guis
        .into_iter()
        .filter(|gui| !existing.contains(gui))
        .collect();
    let added = missing.len();
    for gui in missing {
        let item = build_translation_item(&mut document, &gui, &gui)
            .map_err(|source| xml_edit(target, source))?;
        append_pretty_child(&mut document, root, item, TRANSLATION_INDENT_UNIT)
            .map_err(|source| xml_edit(target, source))?;
    }
    if added > 0 {
        write_bytes(target, &document.to_bytes())?;
    }
    Ok(CreateLanguageXmlReport {
        created: false,
        added,
        already_present: seed_gui_entries - added,
        seed_gui_entries,
    })
}

/// Report from [`reset_language_file`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResetLanguageReport {
    /// True when the German seed was copied byte-for-byte.
    pub copied_legacy_seed: bool,
    /// Number of seeded GUI entries for a freshly generated file.
    pub added: usize,
}

/// Backend of the translator's `Reset` button (74660–74669).
///
/// * German (`$G_LANG = 1`): replace `local\trans_ger.xml` with the bytes of
///   `res\trans_ger.xml`.
/// * Any other language: recreate the target as a fresh skeleton seeded from
///   `res\trans_ger.xml` (all user edits are discarded).
///
/// The replacement is atomic; a missing/empty seed returns an error and leaves
/// the existing file untouched (AutoIt deleted the target before rebuilding).
pub fn reset_language_file(
    local_file: &Path,
    res_dir: &Path,
    language: Language,
) -> Result<ResetLanguageReport, TranslationError> {
    let seed = res_dir.join(LEGACY_TRANSLATION_SEED);
    if language == Language::German {
        let bytes = read_required_bytes(&seed)?;
        write_bytes(local_file, &bytes)?;
        return Ok(ResetLanguageReport {
            copied_legacy_seed: true,
            added: 0,
        });
    }
    let seed_guis = read_deduplicated_seed_guis(&seed)?;
    let added = seed_guis.len();
    write_text(local_file, &render_translations_from_guis(&seed_guis))?;
    Ok(ResetLanguageReport {
        copied_legacy_seed: false,
        added,
    })
}

// ---------------------------------------------------------------------------
// Game text dictionary
// ---------------------------------------------------------------------------

/// Result of [`GameTextDictionary::load_game_texts_xml`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct GameTextXmlRead {
    /// Entries with both `<GUID>` and `<Text>` children.
    pub entries_read: usize,
    /// `<Text>` entries missing one of the two children or an empty GUID.
    pub skipped: usize,
}

/// Result of [`GameTextDictionary::read_mod_lang_text_file`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ModLanguageRead {
    /// True when the file existed and parsed (even if it had no entries).
    pub loaded: bool,
    /// Number of dictionary entries (re)written.
    pub entries_updated: usize,
    /// Entries missing `<GUID>`/`<Text>` or with an empty GUID.
    pub skipped_entries: usize,
    /// Entries that replaced an existing dictionary key.
    pub replaced_existing: usize,
    /// `[AssetData(...) Text]` placeholders substituted.
    pub asset_data_replaced: usize,
    /// Unique GUIDs at or above [`BASE_GUID_LOWEST`] (`ADDUSEDGUID`).
    pub used_guids: Vec<String>,
}

/// Game text dictionary: `$ODICTIONARY` plus `$ODICTORIGINALTEXTS`.
#[derive(Debug, Clone, Default)]
pub struct GameTextDictionary {
    texts: OrderedTextMap,
    original_texts: OrderedTextMap,
}

impl GameTextDictionary {
    /// Empty dictionary.
    pub fn new() -> Self {
        Self::default()
    }

    /// Dictionary of the given `(GUID, text)` entries.
    pub fn from_pairs(pairs: impl IntoIterator<Item = (String, String)>) -> Self {
        let mut dictionary = Self::new();
        for (guid, text) in pairs {
            dictionary.texts.replace(&guid, &text);
        }
        dictionary
    }

    /// Port of `CREATELANGUAGE` (44220–44264).
    ///
    /// Reads `Temp\texts_original.cache` (required) and
    /// `Temp\texts_<game language>.cache` (optional) as `GUID->text` lines.
    /// Both names are resolved ASCII-case-insensitively inside `temp_dir`, so
    /// the canonical `texts_<Canonical>.cache` written by `CreateCache.exe`
    /// and the legacy lower-case spelling are both found (see
    /// [`resolve_cache_file`]). Each value is cleaned with [`clean_game_text`].
    /// Unlike AutoIt:
    ///
    /// * the last valid line for a GUID wins (so mod overrides in the cache
    ///   are not discarded);
    /// * text may contain `->` (split at the first delimiter);
    /// * keys must be positive decimal GUIDs;
    /// * if the selected language cache is missing or yields no entries, the
    ///   current dictionary falls back to the original texts instead of
    ///   returning raw GUIDs;
    /// * a missing or empty original cache returns a structured error rather
    ///   than exiting the process.
    pub fn from_caches(
        temp_dir: &Path,
        game_language: &GameLanguage,
    ) -> Result<Self, TranslationError> {
        let missing_original_path = temp_dir.join("texts_original.cache");
        let Some(original_path) =
            resolve_cache_file_ascii_case(temp_dir, &["texts_original.cache"])
        else {
            return Err(TranslationError::MissingTextCache(missing_original_path));
        };
        let original_bytes = match fs::read(&original_path) {
            Ok(bytes) => bytes,
            Err(source) if source.kind() == std::io::ErrorKind::NotFound => {
                return Err(TranslationError::MissingTextCache(missing_original_path));
            }
            Err(source) => return Err(io_error(&original_path, source)),
        };
        let original_text = decode_cache_bytes(&original_bytes);
        if original_text.is_empty() {
            return Err(TranslationError::EmptyTextCache(original_path));
        }
        let mut original_texts = OrderedTextMap::new();
        for (guid, text) in parse_cache_entries(&original_text) {
            original_texts.replace(&guid, &text);
        }

        let mut texts = OrderedTextMap::new();
        if let Some(current_path) = resolve_cache_file(temp_dir, game_language) {
            match fs::read(&current_path) {
                Ok(bytes) => {
                    let text = decode_cache_bytes(&bytes);
                    for (guid, value) in parse_cache_entries(&text) {
                        texts.replace(&guid, &value);
                    }
                }
                Err(source) if source.kind() == std::io::ErrorKind::NotFound => {}
                Err(source) => return Err(io_error(&current_path, source)),
            }
        }
        if texts.is_empty() {
            texts = original_texts.clone();
        }
        Ok(Self {
            texts,
            original_texts,
        })
    }

    /// Read a game `texts_<language>.xml` directly into a fresh dictionary.
    ///
    /// Ports the C# `integrateAnnoLang` reader (`CreateCache.decompiled.cs:215–237`):
    /// `//Texts/Text`, `GUID`/`Text` children, `<br/>` cleanup. Entities are
    /// decoded once by the tolerant DOM; `<br />` and U+200B are also removed
    /// (see [`clean_game_text`]). Both the current and original dictionaries
    /// are populated; later duplicate GUIDs win.
    pub fn from_game_texts_xml(path: &Path) -> Result<Self, TranslationError> {
        let mut dictionary = Self::new();
        dictionary.load_game_texts_xml(path)?;
        Ok(dictionary)
    }

    /// Overlay a game `texts_<language>.xml` onto this dictionary.
    pub fn load_game_texts_xml(
        &mut self,
        path: &Path,
    ) -> Result<GameTextXmlRead, TranslationError> {
        let bytes = read_required_bytes(path)?;
        let document = parse_document_bytes(path, &bytes)?;
        let mut containers = Vec::new();
        if let Some(root) = document.root_element()
            && document.name(root) == Some("Texts")
        {
            containers.push(root);
        }
        containers.extend(document.descendants_named(document.root(), "Texts"));
        let mut report = GameTextXmlRead::default();
        for container in containers {
            let nodes: Vec<NodeId> = document.children_named(container, "Text").collect();
            for node in nodes {
                let (Some(guid_node), Some(text_node)) =
                    (document.child(node, "GUID"), document.child(node, "Text"))
                else {
                    report.skipped += 1;
                    continue;
                };
                let guid = text_of(&document, guid_node);
                let guid = guid.trim();
                if guid.is_empty() {
                    report.skipped += 1;
                    continue;
                }
                let cleaned = clean_game_text(&text_of(&document, text_node));
                self.original_texts.replace(guid, &cleaned);
                self.texts.replace(guid, &cleaned);
                report.entries_read += 1;
            }
        }
        Ok(report)
    }

    /// Port of `READMODLANGTEXT` with its default filename
    /// (`<mod>\data\config\gui\texts_<game language>.xml`, 44534–44536).
    pub fn read_mod_lang_text(
        &mut self,
        mod_folder: &Path,
        game_language: &GameLanguage,
    ) -> Result<ModLanguageRead, TranslationError> {
        let path = mod_gui_dir(mod_folder).join(game_language.text_file_name());
        self.read_mod_lang_text_file(&path)
    }

    /// Port of `READMODLANGTEXT($MODFOLDER, $FNAME)` (44531–44558) with an
    /// explicit file. A missing file yields `Ok(ModLanguageRead { loaded: false, .. })`
    /// because mods without a language file are normal; parse failures are errors.
    ///
    /// Fixes: entries are paired per `<Text>` Item (a duplicate GUID's own
    /// `<Text>` is used and the later entry wins), GUID keys are trimmed,
    /// `[AssetData(GUID) Text]` placeholders are replaced individually with
    /// surrounding text preserved, and `[AssetData(...)]` resolution plus
    /// cleanup feed every dictionary value. `loaded` is true when the file
    /// parsed, even if it had no entries (AutoIt returned 0 there).
    pub fn read_mod_lang_text_file(
        &mut self,
        path: &Path,
    ) -> Result<ModLanguageRead, TranslationError> {
        let bytes = match fs::read(path) {
            Ok(bytes) => bytes,
            Err(source) if source.kind() == std::io::ErrorKind::NotFound => {
                return Ok(ModLanguageRead::default());
            }
            Err(source) => return Err(io_error(path, source)),
        };
        let document = parse_document_bytes(path, &bytes)?;
        let mut candidates = Vec::new();
        if let Some(root) = document.root_element()
            && document.name(root) == Some("Text")
        {
            candidates.push(root);
        }
        candidates.extend(document.descendants_named(document.root(), "Text"));

        let mut report = ModLanguageRead {
            loaded: true,
            ..ModLanguageRead::default()
        };
        let mut used_seen = HashSet::new();
        for node in candidates {
            let has_guid = document.child(node, "GUID").is_some();
            let has_text = document.child(node, "Text").is_some();
            if !has_guid && !has_text {
                // Inner value `<Text>` or an unrelated Text element.
                continue;
            }
            let (Some(guid_node), Some(text_node)) =
                (document.child(node, "GUID"), document.child(node, "Text"))
            else {
                report.skipped_entries += 1;
                continue;
            };
            let guid = text_of(&document, guid_node);
            let guid = guid.trim().to_owned();
            if guid.is_empty() {
                report.skipped_entries += 1;
                continue;
            }
            if numeric_at_least(&guid, BASE_GUID_LOWEST) && used_seen.insert(guid.clone()) {
                report.used_guids.push(guid.clone());
            }
            let raw = text_of(&document, text_node);
            let (resolved, replacements) = resolve_asset_data_placeholders(&raw, self);
            report.asset_data_replaced += replacements;
            let cleaned = clean_game_text(&resolved);
            if self.texts.contains_key(&guid) {
                report.replaced_existing += 1;
            }
            self.texts.replace(&guid, &cleaned);
            report.entries_updated += 1;
        }
        Ok(report)
    }

    /// Port of `TEXTFORID($ITEMID, $CLEAN = 0)` (44854–44868).
    ///
    /// A dictionary hit returns the stored text; a miss returns the ID itself,
    /// except that `"0"` and the empty string return `""`. The legacy extra
    /// `&amp;` → `&` replacement is intentionally removed: entities are decoded
    /// once at the file boundary, so replacing again would corrupt a literal
    /// `&amp;` in the text.
    pub fn text_for_id(&self, item_id: &str) -> String {
        if item_id.is_empty() {
            return String::new();
        }
        if let Some(text) = self.texts.get(item_id) {
            return text.to_owned();
        }
        if item_id == "0" {
            return String::new();
        }
        item_id.to_owned()
    }

    /// Port of `TEXTFORID($ITEMID, $CLEAN)` with `$CLEAN` = 1 or 2. Cleaning
    /// applies only to dictionary hits; a miss returns the raw ID (or `""`
    /// for `"0"`), exactly like AutoIt.
    pub fn text_for_id_clean(&self, item_id: &str, mode: CleanStringMode) -> String {
        if item_id.is_empty() {
            return String::new();
        }
        if let Some(text) = self.texts.get(item_id) {
            return clean_string(text, mode);
        }
        if item_id == "0" {
            return String::new();
        }
        item_id.to_owned()
    }

    /// Port of `TEXTSFORIDS` (44869–44884): split a `;`-separated ID list,
    /// strip all whitespace from the whole list, look up each token and join
    /// the texts with `;`.
    ///
    /// Fix: unknown IDs are not silently dropped; like `TEXTFORID` they fall
    /// back to the raw ID. Tokens resolving to `""` (e.g. `"0"`) are skipped,
    /// and the `&amp;` double-decode is removed (entities are already decoded).
    pub fn texts_for_ids(&self, item_ids: &str) -> String {
        if item_ids.is_empty() {
            return String::new();
        }
        let compact: String = item_ids
            .chars()
            .filter(|character| !character.is_whitespace())
            .collect();
        if compact.is_empty() {
            return String::new();
        }
        let mut parts = Vec::new();
        for token in compact.split(';') {
            if token.is_empty() {
                continue;
            }
            let value = self.text_for_id(token);
            if !value.is_empty() {
                parts.push(value);
            }
        }
        parts.join(";")
    }

    /// Port of `ADDTEXT` (53356–53359): replace (or add) a dictionary entry.
    /// The dictionary always exists in Rust, so the original `CRITICALERROR`
    /// for an uninitialized dictionary cannot occur.
    pub fn add_text(&mut self, guid: &str, text: &str) {
        self.texts.replace(guid, text);
    }

    /// Port of `ADDTHISTEXT` (53360–53364): store the object name under
    /// `guid` and its description under `description_guid`. AutoIt read
    /// `$INAME`/`$IDESC`; the values are explicit parameters here.
    pub fn add_this_text(
        &mut self,
        guid: &str,
        description_guid: &str,
        name: &str,
        description: &str,
    ) {
        self.texts.replace(guid, name);
        self.texts.replace(description_guid, description);
    }

    /// Port of `OBJTOLANGDICT` (53875–53884): `guid -> object_name`,
    /// `desc_guid -> description`, and (when `Int(chain_guid) > 0`)
    /// `chain_guid -> object_name`.
    pub fn obj_to_lang_dict(
        &mut self,
        description: &str,
        object_name: &str,
        chain_guid: &str,
        guid: &str,
        description_guid: &str,
    ) {
        self.texts.replace(guid, object_name);
        self.texts.replace(description_guid, description);
        if numeric_positive(chain_guid) {
            self.texts.replace(chain_guid, object_name);
        }
    }

    /// Current-language text for `guid` (dictionary hit only).
    pub fn get(&self, guid: &str) -> Option<&str> {
        self.texts.get(guid)
    }

    /// True when the current dictionary contains `guid`.
    pub fn contains_key(&self, guid: &str) -> bool {
        self.texts.contains_key(guid)
    }

    /// Number of current-language entries.
    pub fn len(&self) -> usize {
        self.texts.len()
    }

    /// True when the current dictionary is empty.
    pub fn is_empty(&self) -> bool {
        self.texts.is_empty()
    }

    /// Original-language dictionary entry (`$ODICTORIGINALTEXTS.Exists/Item`).
    pub fn original_text(&self, guid: &str) -> Option<&str> {
        self.original_texts.get(guid)
    }

    /// Number of original-language entries.
    pub fn original_len(&self) -> usize {
        self.original_texts.len()
    }

    fn language_entries(&self, input: &SaveLanguageInput<'_>) -> Vec<(String, String)> {
        let mut entries = Vec::new();
        if numeric_at_least(input.chain_guid, BASE_GUID_LOWEST) {
            entries.push((
                input.chain_guid.to_owned(),
                self.text_for_id(input.output_guid),
            ));
        }
        if numeric_at_least(input.guid, BASE_GUID_LOWEST) {
            entries.push((input.guid.to_owned(), input.object_name.to_owned()));
        }
        if !input.desc.is_empty() && numeric_at_least(input.desc_guid, BASE_GUID_LOWEST) {
            entries.push((input.desc_guid.to_owned(), input.desc.to_owned()));
        }
        for &(guid, text) in input.extra_entries {
            entries.push((guid.to_owned(), text.to_owned()));
        }
        entries
    }

    /// Port of `SAVELANGUAGE` (53908–53958): write one `<ModOps>` language
    /// file with the chain, name, description and extra entries.
    ///
    /// Returns the number of `<Text>` entries.
    pub fn save_language_file(
        &self,
        target: &Path,
        input: &SaveLanguageInput<'_>,
    ) -> Result<usize, TranslationError> {
        let entries = self.language_entries(input);
        let count = entries.len();
        write_text(
            target,
            &language_file_xml(
                entries
                    .iter()
                    .map(|(guid, text)| (guid.as_str(), text.as_str())),
            ),
        )?;
        Ok(count)
    }

    /// Port of `SAVELANGUAGES` (53899–53907): write all eleven
    /// `texts_<language>.xml` files into `gui_dir`, then update the dictionary
    /// via `OBJTOLANGDICT`.
    ///
    /// Files are written before the dictionary is updated; an I/O error leaves
    /// the dictionary unchanged. The directory is created if needed.
    pub fn save_languages_in_dir(
        &mut self,
        gui_dir: &Path,
        input: &SaveLanguageInput<'_>,
    ) -> Result<SaveLanguagesReport, TranslationError> {
        let entries = self.language_entries(input);
        let entries_per_file = entries.len();
        let content = language_file_xml(
            entries
                .iter()
                .map(|(guid, text)| (guid.as_str(), text.as_str())),
        );
        let mut files = Vec::new();
        for language in Language::ALL {
            let target = gui_dir.join(language.text_file_name());
            write_text(&target, &content)?;
            files.push(target);
        }
        self.obj_to_lang_dict(
            input.desc,
            input.object_name,
            input.chain_guid,
            input.guid,
            input.desc_guid,
        );
        Ok(SaveLanguagesReport {
            files,
            entries_per_file,
        })
    }

    /// Prepare an updated `<ModOps>` document for `UPDATETEXT`.
    fn prepare_updated_text(
        bytes: &[u8],
        path: &Path,
        guid: &str,
        text: &str,
    ) -> Result<(Document, usize, usize), TranslationError> {
        let mut document = parse_document_bytes(path, bytes)?;
        let modops = ensure_modops(&mut document, path)?;
        let removed_entries = remove_any_text_entries(&mut document, guid, path)?;
        let entries_written = modops.len();
        for modop in modops {
            append_mod_text_entry(&mut document, modop, guid, text, path)?;
        }
        Ok((document, entries_written, removed_entries))
    }

    /// Port of `UPDATETEXT` (54370–54379) for one explicit language file.
    ///
    /// Removes every `<Text>` with a matching `<GUID>` in the file (the
    /// original `//Text[GUID='...']` query), then appends `<GUID>`/`<Text>` to
    /// every `<ModOp>`. A missing file is a no-op report (checked before the
    /// dictionary, like the original `_XMLFILEOPEN` guard); a GUID absent from
    /// the dictionary is a structured error rather than a null item.
    pub fn update_text_in_file(
        &mut self,
        path: &Path,
        guid: &str,
    ) -> Result<UpdateTextOutcome, TranslationError> {
        let bytes = match fs::read(path) {
            Ok(bytes) => bytes,
            Err(source) if source.kind() == std::io::ErrorKind::NotFound => {
                return Ok(UpdateTextOutcome::FileMissing);
            }
            Err(source) => return Err(io_error(path, source)),
        };
        let Some(text) = self.texts.get(guid).map(str::to_owned) else {
            return Err(TranslationError::MissingDictionaryEntry(guid.to_owned()));
        };
        let (document, entries_written, removed_entries) =
            Self::prepare_updated_text(&bytes, path, guid, &text)?;
        write_bytes(path, &document.to_bytes())?;
        Ok(UpdateTextOutcome::Updated {
            entries_written,
            removed_entries,
        })
    }

    /// Update `texts_<language>.xml` below an explicit `gui_dir`.
    pub fn update_text_in_language_file(
        &mut self,
        gui_dir: &Path,
        language: &GameLanguage,
        guid: &str,
    ) -> Result<UpdateTextOutcome, TranslationError> {
        let path = gui_dir.join(language.text_file_name());
        self.update_text_in_file(&path, guid)
    }

    /// Update every existing `texts_*.xml` below `gui_dir` (including
    /// `texts_brazilian.xml`/`texts_portuguese.xml`).
    ///
    /// Fixes the original hard-coded German update: session files are copied
    /// to twelve languages, so a rename must update all existing copies. Files
    /// are parsed and edited in memory first, then written; a malformed file
    /// aborts before anything is written. A directory with no `texts_*.xml`
    /// files returns an empty report without requiring a dictionary entry.
    pub fn update_text_in_all_language_files(
        &mut self,
        gui_dir: &Path,
        guid: &str,
    ) -> Result<UpdateTextReport, TranslationError> {
        let mut paths = Vec::new();
        for entry in fs::read_dir(gui_dir).map_err(|source| io_error(gui_dir, source))? {
            let entry = entry.map_err(|source| io_error(gui_dir, source))?;
            let file_type = entry
                .file_type()
                .map_err(|source| io_error(&entry.path(), source))?;
            if !file_type.is_file() {
                continue;
            }
            let path = entry.path();
            let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
                continue;
            };
            if name.starts_with("texts_") && name.ends_with(".xml") {
                paths.push(path);
            }
        }
        paths.sort();
        if paths.is_empty() {
            // No language file exists: nothing to update, and no dictionary
            // lookup is needed for a no-op file operation.
            return Ok(UpdateTextReport::default());
        }
        let Some(text) = self.texts.get(guid).map(str::to_owned) else {
            return Err(TranslationError::MissingDictionaryEntry(guid.to_owned()));
        };
        let mut documents = Vec::new();
        let mut entries_written = 0;
        for path in &paths {
            let bytes = fs::read(path).map_err(|source| io_error(path, source))?;
            let (document, count, _removed) =
                Self::prepare_updated_text(&bytes, path, guid, &text)?;
            entries_written += count;
            documents.push((path.clone(), document));
        }
        for (path, document) in &documents {
            write_bytes(path, &document.to_bytes())?;
        }
        Ok(UpdateTextReport {
            updated_files: paths,
            entries_written,
        })
    }

    /// Update the mod's selected-language file below
    /// `<game_root>\mods\<mod_folder>\data\config\gui` (the path `UPDATETEXT`
    /// used, but with an explicit language instead of hard-coded German).
    pub fn update_text_in_mod_language_file(
        &mut self,
        game_root: &Path,
        mod_folder: &str,
        language: &GameLanguage,
        guid: &str,
    ) -> Result<UpdateTextOutcome, TranslationError> {
        let gui_dir = mod_gui_dir_in_game(game_root, mod_folder)?;
        self.update_text_in_language_file(&gui_dir, language, guid)
    }

    /// Update all existing `texts_*.xml` of a mod under
    /// `<game_root>\mods\<mod_folder>\data\config\gui` (session rename fix).
    pub fn update_text_in_mod_all_languages(
        &mut self,
        game_root: &Path,
        mod_folder: &str,
        guid: &str,
    ) -> Result<UpdateTextReport, TranslationError> {
        let gui_dir = mod_gui_dir_in_game(game_root, mod_folder)?;
        self.update_text_in_all_language_files(&gui_dir, guid)
    }
}

/// Inputs of `SAVELANGUAGE`/`SAVELANGUAGES` (53908–53958), with GUI control
/// reads hoisted into explicit values.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SaveLanguageInput<'a> {
    /// Description text (`$DESC`).
    pub desc: &'a str,
    /// Object name (`$ONAME`).
    pub object_name: &'a str,
    /// Production-chain GUID (`$CHAINGUID`); empty when none.
    pub chain_guid: &'a str,
    /// Value of the `$IOUTPUTGUID` control used by `TEXTFORID` for the chain
    /// text. Ignored unless `chain_guid >= BASE_GUID_LOWEST`.
    pub output_guid: &'a str,
    /// Object GUID (`$GUID`).
    pub guid: &'a str,
    /// Description GUID (`$GUID_D`).
    pub desc_guid: &'a str,
    /// Extra entries appended after the standard ones (the vehicle skin branch,
    /// or other caller-computed text entries).
    pub extra_entries: &'a [(&'a str, &'a str)],
}

impl<'a> SaveLanguageInput<'a> {
    /// Inputs without extra entries.
    pub fn new(
        desc: &'a str,
        object_name: &'a str,
        chain_guid: &'a str,
        output_guid: &'a str,
        guid: &'a str,
        desc_guid: &'a str,
    ) -> Self {
        Self {
            desc,
            object_name,
            chain_guid,
            output_guid,
            guid,
            desc_guid,
            extra_entries: &[],
        }
    }

    /// Attach extra `(GUID, text)` entries (e.g. vehicle skin language rows).
    pub fn with_extra_entries(mut self, extra_entries: &'a [(&'a str, &'a str)]) -> Self {
        self.extra_entries = extra_entries;
        self
    }
}

/// Report from [`GameTextDictionary::save_languages_in_dir`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveLanguagesReport {
    /// The eleven written `texts_<language>.xml` paths.
    pub files: Vec<PathBuf>,
    /// Number of `<Text>` entries in each file.
    pub entries_per_file: usize,
}

/// Result of updating one language file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateTextOutcome {
    /// File missing; the original `UPDATETEXT` silently did nothing.
    FileMissing,
    /// Entry replaced and appended.
    Updated {
        /// Number of `<ModOp>` elements that received a `<Text>` entry.
        entries_written: usize,
        /// Number of old `<Text>` entries removed.
        removed_entries: usize,
    },
}

/// Report from updating all language files.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UpdateTextReport {
    /// Files that existed and were rewritten.
    pub updated_files: Vec<PathBuf>,
    /// Total `<Text>` entries written across files.
    pub entries_written: usize,
}

/// Report from [`add_gui_text`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GuiTextWriteReport {
    /// True when the GUID was below [`BASE_GUID_LOWEST`] and nothing was written.
    pub skipped_below_threshold: bool,
    /// Number of existing same-GUID `<Text>` entries replaced.
    pub replaced_entries: usize,
    /// Files created or rewritten.
    pub written_files: Vec<PathBuf>,
}

/// Report from [`remove_gui_text`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RemoveGuiTextReport {
    /// Number of `<Text>` entries removed across all files.
    pub removed_entries: usize,
    /// Files that lost at least one entry and were rewritten.
    pub changed_files: Vec<PathBuf>,
    /// Language files that did not exist (reported, not an error).
    pub missing_files: Vec<PathBuf>,
}

/// Report from [`save_text_to_language_files`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SaveTextToLanguageFilesReport {
    /// Existing files that were rewritten.
    pub updated_files: Vec<PathBuf>,
    /// Language files that did not exist and were skipped.
    pub missing_files: Vec<PathBuf>,
}

/// `<mod_root>\data\config\gui`.
pub fn mod_gui_dir(mod_root: &Path) -> PathBuf {
    mod_root.join("data").join("config").join("gui")
}

fn mod_gui_dir_in_game(game_root: &Path, mod_folder: &str) -> Result<PathBuf, TranslationError> {
    let safe =
        SafeRelativePath::parse(mod_folder).map_err(|source| TranslationError::UnsafeModPath {
            mod_folder: mod_folder.to_owned(),
            source,
        })?;
    Ok(game_root
        .join(GAME_MODS_DIR)
        .join(safe.as_path())
        .join("data")
        .join("config")
        .join("gui"))
}

// ---------------------------------------------------------------------------
// Mod language XML helpers and free functions
// ---------------------------------------------------------------------------

/// All `<ModOp>` elements (including a root named `ModOp`).
fn modop_elements(document: &Document) -> Vec<NodeId> {
    let mut modops = Vec::new();
    if let Some(root) = document.root_element()
        && document.name(root) == Some("ModOp")
    {
        modops.push(root);
    }
    modops.extend(document.descendants_named(document.root(), "ModOp"));
    modops
}

/// Return the existing `<ModOp>` elements, or create one under a `<ModOps>`
/// root. Fixes silent text drops in files whose `<ModOps>` root has no ModOp.
fn ensure_modops(document: &mut Document, path: &Path) -> Result<Vec<NodeId>, TranslationError> {
    let modops = modop_elements(document);
    if !modops.is_empty() {
        return Ok(modops);
    }
    let root = require_root(document, path, "ModOps")?;
    let modop = document
        .new_element("ModOp")
        .map_err(|source| xml_edit(path, source))?;
    document
        .set_attr(modop, "Type", "add")
        .map_err(|source| xml_edit(path, source))?;
    document
        .set_attr(modop, "Path", "/TextExport/Texts")
        .map_err(|source| xml_edit(path, source))?;
    append_pretty_child(document, root, modop, MOD_INDENT_UNIT)
        .map_err(|source| xml_edit(path, source))?;
    Ok(vec![modop])
}

/// Build a detached `<Text><GUID>..</GUID><Text>..</Text></Text>`.
fn build_mod_text_entry(
    document: &mut Document,
    guid: &str,
    text: &str,
) -> Result<NodeId, XmlError> {
    let entry = document.new_element("Text")?;
    let guid_node = document.new_element("GUID")?;
    document.set_text_content(guid_node, guid)?;
    document.append_child(entry, guid_node)?;
    let text_node = document.new_element("Text")?;
    document.set_text_content(text_node, text)?;
    document.append_child(entry, text_node)?;
    Ok(entry)
}

fn append_mod_text_entry(
    document: &mut Document,
    modop: NodeId,
    guid: &str,
    text: &str,
    path: &Path,
) -> Result<(), TranslationError> {
    let entry =
        build_mod_text_entry(document, guid, text).map_err(|source| xml_edit(path, source))?;
    append_pretty_child(document, modop, entry, MOD_INDENT_UNIT)
        .map_err(|source| xml_edit(path, source))?;
    Ok(())
}

fn text_entry_matches(document: &Document, entry: NodeId, guid: &str) -> bool {
    document
        .child(entry, "GUID")
        .is_some_and(|node| text_of(document, node).trim() == guid.trim())
}

/// Remove `<ModOp>/<Text>` entries with a matching GUID from every ModOp.
fn remove_modop_text_entries(
    document: &mut Document,
    guid: &str,
    path: &Path,
) -> Result<usize, TranslationError> {
    let matches: Vec<NodeId> = {
        let mut entries = Vec::new();
        for modop in modop_elements(document) {
            for entry in document.children_named(modop, "Text") {
                if text_entry_matches(document, entry, guid) {
                    entries.push(entry);
                }
            }
        }
        entries
    };
    for entry in &matches {
        remove_node_tidy(document, *entry).map_err(|source| xml_edit(path, source))?;
    }
    Ok(matches.len())
}

/// Remove every `<Text>` with a matching `<GUID>` anywhere (the
/// `//Text[GUID='...']` query of `REMOVEGUITEXT`/`UPDATETEXT`).
fn remove_any_text_entries(
    document: &mut Document,
    guid: &str,
    path: &Path,
) -> Result<usize, TranslationError> {
    let mut candidates = Vec::new();
    if let Some(root) = document.root_element()
        && document.name(root) == Some("Text")
    {
        candidates.push(root);
    }
    candidates.extend(document.descendants_named(document.root(), "Text"));
    let matches: Vec<NodeId> = candidates
        .into_iter()
        .filter(|&entry| text_entry_matches(document, entry, guid))
        .collect();
    for entry in &matches {
        remove_node_tidy(document, *entry).map_err(|source| xml_edit(path, source))?;
    }
    Ok(matches.len())
}

/// A language file of a mod as `BeautifyXML.exe` leaves it (53957): CRLF, two
/// spaces per level, no line break at the end.
pub fn language_file_xml<'a>(entries: impl IntoIterator<Item = (&'a str, &'a str)>) -> String {
    let mut output =
        String::from("<ModOps>\r\n  <ModOp Type=\"add\" Path=\"/TextExport/Texts\">\r\n");
    for (guid, text) in entries {
        // The original's XML parser turns every line break into one LF.
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        output.push_str(&format!(
            "    <Text>\r\n      <GUID>{}</GUID>\r\n      <Text>{}</Text>\r\n    </Text>\r\n",
            escape_xml_text(guid),
            escape_xml_text(&text)
        ));
    }
    output.push_str("  </ModOp>\r\n</ModOps>");
    output
}

/// Fresh `<ModOps>` file created by `ADDGUITEXT` (`_XMLCREATEFILE` produced an
/// XML declaration); formatted with two-space indentation.
fn render_new_gui_text_file(guid: &str, text: &str) -> String {
    format!(
        "<?xml version=\"1.0\"?>\n<ModOps>\n  <ModOp Type=\"add\" Path=\"/TextExport/Texts\">\n    <Text>\n      <GUID>{}</GUID>\n      <Text>{}</Text>\n    </Text>\n  </ModOp>\n</ModOps>\n",
        escape_xml_text(guid),
        escape_xml_text(text)
    )
}

/// Port of `ADDGUITEXT` (53852–53874).
///
/// `mod_root` is the mod folder (`$GGTARGET & SORTER() & $MODNAME`); the
/// `data/config/gui` directory is created and all eleven `texts_*.xml` files
/// are created or updated. GUIDs below [`BASE_GUID_LOWEST`] are skipped. A
/// same-GUID entry is replaced in every file. Existing files keep their
/// content/encoding; a missing `<ModOp>` is created; a root other than
/// `<ModOps>` is an error.
pub fn add_gui_text(
    mod_root: &Path,
    guid: &str,
    text: &str,
) -> Result<GuiTextWriteReport, TranslationError> {
    if !numeric_at_least(guid, BASE_GUID_LOWEST) {
        return Ok(GuiTextWriteReport {
            skipped_below_threshold: true,
            ..GuiTextWriteReport::default()
        });
    }
    let gui_dir = mod_gui_dir(mod_root);
    let mut plans: Vec<(PathBuf, Vec<u8>)> = Vec::new();
    let mut replaced_entries = 0;
    for language in Language::ALL {
        let path = gui_dir.join(language.text_file_name());
        let bytes = if path.exists() {
            let bytes = fs::read(&path).map_err(|source| io_error(&path, source))?;
            let mut document = parse_document_bytes(&path, &bytes)?;
            let modops = ensure_modops(&mut document, &path)?;
            replaced_entries += remove_modop_text_entries(&mut document, guid, &path)?;
            for modop in modops {
                append_mod_text_entry(&mut document, modop, guid, text, &path)?;
            }
            document.to_bytes()
        } else {
            render_new_gui_text_file(guid, text).into_bytes()
        };
        plans.push((path, bytes));
    }
    let mut written_files = Vec::new();
    for (path, bytes) in plans {
        write_bytes(&path, &bytes)?;
        written_files.push(path);
    }
    Ok(GuiTextWriteReport {
        skipped_below_threshold: false,
        replaced_entries,
        written_files,
    })
}

/// Port of `REMOVEGUITEXT` (53838–53851).
///
/// `mod_root` is the mod folder; all existing `texts_*.xml` files are scanned
/// and `<ModOp>/<Text>` entries with a matching GUID are removed. Missing
/// files are reported (the original showed an info message for each). Files
/// with no matching entry are left byte-identical.
pub fn remove_gui_text(
    mod_root: &Path,
    guid: &str,
) -> Result<RemoveGuiTextReport, TranslationError> {
    let gui_dir = mod_gui_dir(mod_root);
    let mut report = RemoveGuiTextReport::default();
    let mut writes: Vec<(PathBuf, Vec<u8>)> = Vec::new();
    for language in Language::ALL {
        let path = gui_dir.join(language.text_file_name());
        if !path.exists() {
            report.missing_files.push(path);
            continue;
        }
        let bytes = fs::read(&path).map_err(|source| io_error(&path, source))?;
        let mut document = parse_document_bytes(&path, &bytes)?;
        let removed = remove_modop_text_entries(&mut document, guid, &path)?;
        if removed > 0 {
            report.removed_entries += removed;
            report.changed_files.push(path.clone());
            writes.push((path, document.to_bytes()));
        }
    }
    for (path, bytes) in writes {
        write_bytes(&path, &bytes)?;
    }
    Ok(report)
}

/// Port of `SAVETEXTTOLANGUAGEFILES` (53885–53898).
///
/// `gui_dir` is the mod's `data/config/gui` directory (`$GGTARGET & SORTER() &
/// $MODFOLDER & "\data\config\gui"`). Existing language files get the
/// `<GUID>`/`<Text>` entry in every `<ModOp>`; missing files are skipped and
/// reported (fixing the original infinite loop). A same-GUID entry is replaced
/// instead of duplicated.
pub fn save_text_to_language_files(
    gui_dir: &Path,
    guid: &str,
    text: &str,
) -> Result<SaveTextToLanguageFilesReport, TranslationError> {
    let mut report = SaveTextToLanguageFilesReport::default();
    let mut plans: Vec<(PathBuf, Vec<u8>)> = Vec::new();
    for language in Language::ALL {
        let path = gui_dir.join(language.text_file_name());
        if !path.exists() {
            report.missing_files.push(path);
            continue;
        }
        let bytes = fs::read(&path).map_err(|source| io_error(&path, source))?;
        let mut document = parse_document_bytes(&path, &bytes)?;
        let modops = ensure_modops(&mut document, &path)?;
        remove_modop_text_entries(&mut document, guid, &path)?;
        for modop in modops {
            append_mod_text_entry(&mut document, modop, guid, text, &path)?;
        }
        report.updated_files.push(path.clone());
        plans.push((path, document.to_bytes()));
    }
    for (path, bytes) in plans {
        write_bytes(&path, &bytes)?;
    }
    Ok(report)
}

// ---------------------------------------------------------------------------
// Numeric helpers
// ---------------------------------------------------------------------------

/// AutoIt `Int()`-style numeric prefix: leading whitespace, an optional sign
/// and decimal digits; anything else yields 0. Used for GUID threshold
/// comparisons (`$CHAINGUID >= $G_BASEGUIDLOWEST`, `Int($CHAINGUID) > 0`).
fn numeric_prefix(value: &str) -> i128 {
    let trimmed = value.trim();
    let (negative, rest) = match trimmed.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, trimmed.strip_prefix('+').unwrap_or(trimmed)),
    };
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    if digits.is_empty() {
        return 0;
    }
    let magnitude = digits.parse::<i128>().unwrap_or(i128::MAX);
    if negative { -magnitude } else { magnitude }
}

fn numeric_at_least(value: &str, base: i64) -> bool {
    numeric_prefix(value) >= i128::from(base)
}

fn numeric_positive(value: &str) -> bool {
    numeric_prefix(value) > 0
}

/// Resolve every `[AssetData(<guid>) Text]` placeholder in `text` by
/// `TEXTFORID` lookup, preserving surrounding text. Returns the result and the
/// number of substituted placeholders. Unclosed markers are left literal.
fn resolve_asset_data_placeholders(text: &str, dictionary: &GameTextDictionary) -> (String, usize) {
    const PREFIX: &str = "[AssetData(";
    const SUFFIX: &str = ") Text]";
    if !text.contains(PREFIX) {
        return (text.to_owned(), 0);
    }
    let mut output = String::with_capacity(text.len());
    let mut remaining = text;
    let mut resolved = 0;
    while let Some(start) = remaining.find(PREFIX) {
        output.push_str(&remaining[..start]);
        let after = &remaining[start + PREFIX.len()..];
        if let Some(end) = after.find(SUFFIX) {
            let guid = after[..end].trim();
            output.push_str(&dictionary.text_for_id(guid));
            resolved += 1;
            remaining = &after[end + SUFFIX.len()..];
        } else {
            output.push_str(PREFIX);
            remaining = after;
        }
    }
    output.push_str(remaining);
    (output, resolved)
}

// ---------------------------------------------------------------------------
// Cache text helpers
// ---------------------------------------------------------------------------

/// Decode a cache file: UTF-8 (BOM optional), UTF-16 BOMs, or a Windows-1252
/// fallback for undeclared legacy bytes. AutoIt's default text read could
/// mis-decode BOM-less UTF-8 as ANSI, corrupting umlauts; the Rust port always
/// reads UTF-8 first.
fn decode_cache_bytes(bytes: &[u8]) -> String {
    if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        return String::from_utf8_lossy(rest).into_owned();
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        if rest.len() % 2 == 0 {
            let units: Vec<u16> = rest
                .chunks(2)
                .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
                .collect();
            return String::from_utf16_lossy(&units);
        }
        return String::from_utf8_lossy(rest).into_owned();
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        if rest.len() % 2 == 0 {
            let units: Vec<u16> = rest
                .chunks(2)
                .map(|pair| u16::from_be_bytes([pair[0], pair[1]]))
                .collect();
            return String::from_utf16_lossy(&units);
        }
        return String::from_utf8_lossy(rest).into_owned();
    }
    match std::str::from_utf8(bytes) {
        Ok(text) => text.to_owned(),
        Err(_) => decode_windows_1252(bytes),
    }
}

fn decode_windows_1252(bytes: &[u8]) -> String {
    // Windows-1252 C1 range (0x80..=0x9F); undefined positions map 1:1 to
    // their code point, like a lenient single-byte decoder.
    const C1: [char; 32] = [
        '\u{20AC}', '\u{0081}', '\u{201A}', '\u{0192}', '\u{201E}', '\u{2026}', '\u{2020}',
        '\u{2021}', '\u{02C6}', '\u{2030}', '\u{0160}', '\u{2039}', '\u{0152}', '\u{008D}',
        '\u{017D}', '\u{008F}', '\u{0090}', '\u{2018}', '\u{2019}', '\u{201C}', '\u{201D}',
        '\u{2022}', '\u{2013}', '\u{2014}', '\u{02DC}', '\u{2122}', '\u{0161}', '\u{203A}',
        '\u{0153}', '\u{009D}', '\u{017E}', '\u{0178}',
    ];
    bytes
        .iter()
        .map(|&byte| {
            if (0x80..=0x9F).contains(&byte) {
                C1[(byte - 0x80) as usize]
            } else {
                char::from(byte)
            }
        })
        .collect()
}

/// Split text into lines like the AutoIt/C# cache readers: CRLF, LF and CR
/// terminate a line; a trailing terminator does not add an empty line.
fn split_text_lines(text: &str) -> Vec<String> {
    let mut lines = Vec::new();
    let mut current = String::new();
    let mut chars = text.chars().peekable();
    while let Some(character) = chars.next() {
        match character {
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                lines.push(std::mem::take(&mut current));
            }
            '\n' => lines.push(std::mem::take(&mut current)),
            other => current.push(other),
        }
    }
    if !current.is_empty() {
        lines.push(current);
    }
    lines
}

/// Parse `GUID->text` cache lines. Keys must be positive decimal GUIDs; the
/// first `->` separates key and value, so values may contain `->`. Values are
/// cleaned with [`clean_game_text`].
fn parse_cache_entries(text: &str) -> Vec<(String, String)> {
    let mut entries = Vec::new();
    for line in split_text_lines(text) {
        let Some((key, value)) = line.split_once("->") else {
            continue;
        };
        let key = key.trim();
        if key.is_empty() || !key.bytes().all(|byte| byte.is_ascii_digit()) {
            continue;
        }
        if key.parse::<u128>().map(|value| value == 0).unwrap_or(true) {
            continue;
        }
        entries.push((key.to_owned(), clean_game_text(value)));
    }
    entries
}

// ---------------------------------------------------------------------------
// Language state: GUISWITCHLANG / GAMESWITCHLANG / SETLANG backend
// ---------------------------------------------------------------------------

/// Backend state of `SETLANG`, `GAMESWITCHLANG` and `GUISWITCHLANG`: the UI
/// language (`$G_LANG`), the game language (`$G_GAME_LANGUAGE`) and the GUI
/// dictionary (`$ODICTTRANS`, `None` until loaded like the initial `0`).
///
/// The default is English for both languages (the task's required default;
/// AutoIt's `INILOAD` default was German, 55120–55121). `GUISWITCHLANG`'s
/// dialog, wait splash, `*.quick` cleanup and `RELOADAPP` (the GUI rebuilds
/// editor forms in place; the F44 restart runs through
/// `modtool-gui::app::run`), and `SETLANG`'s bitmap/HTML/button updates are
/// GUI-side and not part of this type.
/// `local_dir` arguments are the `local` directory itself (for example
/// `@ScriptDir\local`), not the application root; [`local_translation_path`]
/// composes that path from an application root.
#[derive(Debug, Clone, Default)]
pub struct LanguageSelection {
    ui_language: Language,
    game_language: GameLanguage,
    gui_translations: Option<GuiTranslations>,
}

impl LanguageSelection {
    /// Explicit UI and game language state, no GUI dictionary loaded yet.
    pub fn new(ui_language: Language, game_language: GameLanguage) -> Self {
        Self {
            ui_language,
            game_language,
            gui_translations: None,
        }
    }

    /// English UI and game language, no GUI dictionary loaded yet.
    pub fn english() -> Self {
        Self::default()
    }

    /// Current UI language (`$G_LANG`).
    pub fn ui_language(&self) -> Language {
        self.ui_language
    }

    /// Current game language (`$G_GAME_LANGUAGE`).
    pub fn game_language(&self) -> &GameLanguage {
        &self.game_language
    }

    /// Loaded GUI dictionary, if `SETLANG`/`load_gui_translations` ran.
    pub fn gui_translations(&self) -> Option<&GuiTranslations> {
        self.gui_translations.as_ref()
    }

    /// Set the game language without touching the UI language.
    pub fn set_game_language(&mut self, game_language: GameLanguage) {
        self.game_language = game_language;
    }

    /// Port of `SETLANG` (52965–52977) for an explicit language: load
    /// `trans_<suffix>.xml` directly below `local_dir` (`CREATEGUITRANS`,
    /// creating an empty file when missing) and set the UI language. GUI
    /// bitmap, HTML home and Home/Close label updates are GUI-only.
    pub fn set_language(
        &mut self,
        local_dir: &Path,
        language: Language,
    ) -> Result<(), TranslationError> {
        let file = local_dir.join(language.gui_file_name());
        let translations = GuiTranslations::load_or_create(&file)?;
        self.ui_language = language;
        self.gui_translations = Some(translations);
        Ok(())
    }

    /// `SETLANG(Int($RES))`: set the UI language from a 0-based choice index.
    /// An out-of-range index is an error and leaves state unchanged.
    pub fn set_ui_language(
        &mut self,
        local_dir: &Path,
        response: usize,
    ) -> Result<(), TranslationError> {
        let language = Language::from_index(response)
            .ok_or_else(|| TranslationError::InvalidLanguageSelection(response.to_string()))?;
        self.set_language(local_dir, language)
    }

    /// Initial `$ODICTTRANS = CREATEGUITRANS($G_LANG)` load (55389) for the
    /// currently selected UI language.
    pub fn load_gui_translations(&mut self, local_dir: &Path) -> Result<(), TranslationError> {
        let file = local_dir.join(self.ui_language.gui_file_name());
        let translations = GuiTranslations::load_or_create(&file)?;
        self.gui_translations = Some(translations);
        Ok(())
    }

    /// Port of `GAMESWITCHLANG($RES)` (52955–52964): set the game language to
    /// the lower-cased name of choice `response`.
    pub fn game_switch_lang(&mut self, response: usize) -> Result<GameLanguage, TranslationError> {
        let language = game_language_for_choice(response)?;
        self.game_language = language.clone();
        Ok(language)
    }

    /// Backend of `GUISWITCHLANG` (52936–52954): select the UI language,
    /// load its GUI dictionary and set the matching game language.
    ///
    /// The quick-choice dialog, wait splash, `Temp\*.quick` deletion and
    /// `RELOADAPP` restart are GUI/application-layer work: editors rebuild
    /// their forms in place, and F44's `RELOADAPP` is handled by
    /// `modtool-gui::app::run`.
    pub fn switch_language(
        &mut self,
        local_dir: &Path,
        response: usize,
    ) -> Result<(), TranslationError> {
        let language = Language::from_index(response)
            .ok_or_else(|| TranslationError::InvalidLanguageSelection(response.to_string()))?;
        let file = local_dir.join(language.gui_file_name());
        let translations = GuiTranslations::load_or_create(&file)?;
        self.ui_language = language;
        self.game_language = Language::game_language(language);
        self.gui_translations = Some(translations);
        Ok(())
    }

    /// Port of `GUI_TRANSLATE`/`GT` through the current dictionary; falls back
    /// to the unchanged text before the dictionary is loaded.
    pub fn translate(&self, text: &str) -> String {
        gui_translate(self.gui_translations.as_ref(), text)
    }

    /// Port of `GT` (51888–51890).
    pub fn gt(&self, text: &str) -> String {
        self.translate(text)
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
