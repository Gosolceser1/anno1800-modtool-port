//! The languages of the program, its window texts and the texts of the game
//! and of mods.
//!
//! # Mistakes of the original that are corrected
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

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::sync::atomic::{AtomicU64, Ordering};

use modtool_core::asset_xml::{Document, NodeId, NodeKind, XmlError};
use modtool_core::path::{SafePathError, SafeRelativePath};
use modtool_core::xml::XmlFileError;
use modtool_tools::pretty::serialize_pretty;
use thiserror::Error;

use crate::editors::autoit_int;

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

impl From<XmlFileError> for TranslationError {
    fn from(error: XmlFileError) -> Self {
        match error {
            XmlFileError::Io(path, source) => Self::Io { path, source },
            XmlFileError::Xml(path, source) => Self::Xml { path, source },
        }
    }
}

mod cleanup;
mod files;
mod game_texts;
mod languages;
mod program_texts;

pub use cleanup::*;
pub use files::*;
pub use game_texts::*;
pub use languages::*;
pub use program_texts::*;
