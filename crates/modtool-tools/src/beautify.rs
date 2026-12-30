//! Direct Rust port of `BeautifyXML.exe` (ILSpy:
//! `_research/extracted/ilspy/BeautifyXML/BeautifyXML.decompiled.cs`, 186
//! lines).
//!
//! # C# function -> Rust mapping
//!
//! | C# function | C# lines | Rust |
//! |---|---|---|
//! | `Main` | 34-85 | [`BeautifyXml::run_cli`] / [`BeautifyXml::run_to`] |
//! | `ReadProperties` | 87-104 | [`read_properties`] (shared with AssetFix) |
//! | `ReadDictionary` | 106-117 | [`read_dictionary`] (shared with AssetFix) |
//! | `translate` | 119-126 | [`crate::common::translate_text`] |
//! | `commentFile` | 128-185 | [`comment_file`] + [`BeautifyXml::run_to`] |
//!
//! `BeautifyXML <source> [-d:dest] [-c]` loads the file with `XmlDocument`,
//! saves it with `.NET` indentation (this is the "beautify" formatting), and
//! with `-c` reloads the saved file, removes all comments except those
//! containing `Author:`/`Autor:`, and inserts localized comments after
//! whitelisted property elements.
//!
//! # Deliberate deviations (bug fixes)
//!
//! * **Unconditional German dictionary load**: C# called
//!   `ReadDictionary("german")` before checking `-c`, so formatting even an
//!   unrelated file crashed when `..\source_xml\texts_german.xml` was absent.
//!   The port loads the dictionary and `properties.xml` only when `-c` is
//!   requested. `BeautifyXml::new(texts_german, properties)` keeps the C#
//!   dependency explicit for comment runs; [`BeautifyXml::unlocalized`] allows
//!   formatting without resources (comments would yield no translations).
//! * **Stale `newChild` insertion**: when `CreateComment` threw for an
//!   invalid comment, C# could insert the previous element's comment again
//!   (and logged the text). The port skips the element and records a warning.
//! * **`InnerXml.Contains("<")`** is checked as "has child markup" including
//!   CDATA/comments/PIs, matching the loaded DOM.
//! * **Destination save**: the formatted output is computed completely and
//!   saved atomically; an error never leaves a truncated file. C# saved once
//!   before comment insertion and again after, so a comment failure could
//!   leave a partially processed file.
//! * **Encoding**: the output keeps the source document's encoding and BOM
//!   flag (see [`crate::pretty`]); C# `XmlDocument.Save` could silently change
//!   the encoding/BOM. XML declarations are preserved.
//! * **Tolerant parsing**: `</>` (Anno's empty closing tag) and recoverable
//!   malformed markup are accepted and normalised by the tolerant DOM where
//!   C# `XmlDocument.Load` would throw. This makes BeautifyXML usable on the
//!   legacy game XML variants; it is a permissive extension, not a data-loss
//!   risk because unparsable content is recovered and serialized.
//! * **`-d:` parsing fixed**: C# used
//!   `args.First(p => p.Contains("-d:")).Remove(0,3)` — if an argument merely
//!   contained `-d:` (for example `foo-d:bar`) it stripped the first three
//!   characters anyway and wrote to a wrong path such as `-d:bar` (possibly in
//!   the working directory). The port only recognises an argument that starts
//!   with `-d:`, strips exactly that prefix, and ignores other arguments that
//!   merely contain the text. `-d:out.xml` behaves as before.
//!
//! Behaviour intentionally preserved:
//! * In-place formatting when no `-d:` is given.
//! * Comment removal preserves only comments containing the exact substrings
//!   `Author:` or `Autor:` (case-sensitive), including at top level.
//! * Only elements whose name appears in `properties.xml` with `InnerText ==
//!   "0"`, without child markup, and whose `InnerText` translates to a string
//!   longer than 3 UTF-16 code units get a comment.
//! * Sanitization via the shared
//!   [`modtool_anno::legacy_split::sanitize_comment_text`]: invalid Windows
//!   filename chars → `_`, strip outside U+0020..U+00FF, remove `<`, `>`, `!`,
//!   collapse hyphen runs, wrap in spaces, truncate to 128 + `...`. The shared
//!   helper fixes the C# one-pass `Replace("--", "-")` defect (a run of four
//!   hyphens used to leave `--` and made the comment illegal); it now
//!   collapses until no `--` remains, so `"----"` becomes `" - "`. The
//!   C#-logical bypass around comment rejection is therefore not reachable
//!   for normal translations; the defensive `skipped_invalid_comments`
//!   counter remains for malformed/injected data.
//! * The German dictionary is fixed (no language argument), as in C#.
//! * `-c` must be an exact argument token.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use modtool_core::asset_xml::Document;
use serde::Serialize;

use crate::common::{
    ToolsError, all_comment_nodes, ensure_output_not_input, insert_localized_comments,
    read_dictionary_file, read_document, read_properties_file,
};
use crate::pretty::{serialize_pretty, serialize_pretty_bytes};

/// Banner/help text from C# `Main` (lines 38-48), returned by
/// [`BeautifyXml::run_cli`] when no arguments are supplied.
pub const BEAUTIFY_HELP: &str = "\n-----------------------------------\nBeautifyXML 1.0, 2022 by Pogobuckel\n-----------------------------------\nSyntax:\nBeautifyXML <source> [-d:dest] [-c]\n\nFormats XML document\n\n-c add comments for GUIDs\n\n";

/// Report of a `commentFile` pass.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct CommentFileReport {
    pub removed_comments: usize,
    pub comments_inserted: usize,
    pub skipped_invalid_comments: usize,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
}

/// Report of one BeautifyXML run.
#[derive(Debug, Clone, Serialize)]
pub struct BeautifyReport {
    pub source: PathBuf,
    pub dest: PathBuf,
    pub comments_requested: bool,
    pub in_place: bool,
    pub removed_comments: usize,
    pub comments_inserted: usize,
    pub skipped_invalid_comments: usize,
    pub property_names: usize,
    pub translator_entries: usize,
    pub output_bytes: usize,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
}

/// BeautifyXML engine. The German dictionary and `properties.xml` are explicit
/// inputs; both are only read when `-c` is requested (bug fix).
#[derive(Debug, Clone, Default)]
pub struct BeautifyXml {
    texts_german: Option<PathBuf>,
    properties: Option<PathBuf>,
}

impl BeautifyXml {
    /// Build with explicit `texts_german.xml` and `properties.xml` paths (the
    /// C# resources under `..\source_xml`).
    pub fn new(texts_german: impl Into<PathBuf>, properties: impl Into<PathBuf>) -> Self {
        Self {
            texts_german: Some(texts_german.into()),
            properties: Some(properties.into()),
        }
    }

    /// Build for formatting without resources. `-c` requests fail with a clear
    /// error because no German texts/properties were configured.
    pub fn unlocalized() -> Self {
        Self::default()
    }

    /// Map `..\source_xml\texts_german.xml` and `properties.xml` beneath an
    /// explicit `source_xml` directory.
    pub fn for_source_xml(source_xml_dir: impl Into<PathBuf>) -> Self {
        let root = source_xml_dir.into();
        Self {
            texts_german: Some(root.join("texts_german.xml")),
            properties: Some(root.join("properties.xml")),
        }
    }

    /// C# `ReadDictionary("german")`.
    pub fn read_dictionary(&self) -> Result<HashMap<String, String>, ToolsError> {
        let Some(path) = &self.texts_german else {
            return Err(ToolsError::InvalidArguments(
                "BeautifyXml has no German texts file configured".to_owned(),
            ));
        };
        read_dictionary_file(path)
    }

    /// C# `ReadProperties`.
    pub fn read_properties(&self) -> Result<HashSet<String>, ToolsError> {
        let Some(path) = &self.properties else {
            return Err(ToolsError::InvalidArguments(
                "BeautifyXml has no properties.xml configured".to_owned(),
            ));
        };
        read_properties_file(path)
    }

    /// Format `source` in place (C# default when no `-d:` is given).
    pub fn run(&self, source: &Path, comments: bool) -> Result<BeautifyReport, ToolsError> {
        self.run_to(source, source, comments)
    }

    /// Format `source` and save the result to `dest` (which may equal `source`
    /// for the C# in-place default). The formatted document is written
    /// atomically; with `comments`, the C# post-processing (comment removal +
    /// localized insertion) is applied before the single save.
    pub fn run_to(
        &self,
        source: &Path,
        dest: &Path,
        comments: bool,
    ) -> Result<BeautifyReport, ToolsError> {
        if comments {
            // C# called ReadDictionary unconditionally before loading the
            // source; the port only pays for resources when comments are
            // needed (bug fix). Missing files are reported, not swallowed.
            if let Some(path) = &self.texts_german {
                if !path.is_file() {
                    return Err(ToolsError::MissingInput(path.clone()));
                }
            } else {
                return Err(ToolsError::InvalidArguments(
                    "BeautifyXML -c requires a German texts file (texts_german.xml)".to_owned(),
                ));
            }
            if let Some(path) = &self.properties {
                if !path.is_file() {
                    return Err(ToolsError::MissingInput(path.clone()));
                }
            } else {
                return Err(ToolsError::InvalidArguments(
                    "BeautifyXML -c requires properties.xml".to_owned(),
                ));
            }
        }

        // Do not let the destination clobber the dictionary/properties inputs.
        // In-place formatting of `source` is allowed by design.
        let mut resource_guard: Vec<PathBuf> = Vec::new();
        if comments {
            if let Some(path) = &self.texts_german {
                resource_guard.push(path.clone());
            }
            if let Some(path) = &self.properties {
                resource_guard.push(path.clone());
            }
        }
        let guard_refs: Vec<&Path> = resource_guard.iter().map(PathBuf::as_path).collect();
        ensure_output_not_input(dest, &guard_refs)?;

        let translator = if comments {
            self.read_dictionary()?
        } else {
            HashMap::new()
        };
        let property_names = if comments {
            self.read_properties()?
        } else {
            HashSet::new()
        };

        let mut document = read_document(source)?;
        if document.root_element().is_none() {
            // C# XmlDocument.Load throws "Root element is missing"; the
            // tolerant parser returns an empty document, which must not be
            // written back as an empty "formatted" file.
            return Err(ToolsError::missing_element(
                source.display().to_string(),
                "root element",
            ));
        }
        let mut comment_report = CommentFileReport::default();
        if comments {
            comment_report = comment_file(&mut document, &property_names, &translator);
        }
        let bytes = serialize_pretty_bytes(&document);
        crate::common::write_atomic(dest, &bytes)?;
        Ok(BeautifyReport {
            source: source.to_path_buf(),
            dest: dest.to_path_buf(),
            comments_requested: comments,
            in_place: source == dest,
            removed_comments: comment_report.removed_comments,
            comments_inserted: comment_report.comments_inserted,
            skipped_invalid_comments: comment_report.skipped_invalid_comments,
            property_names: property_names.len(),
            translator_entries: translator.len(),
            output_bytes: bytes.len(),
            warnings: comment_report.warnings,
        })
    }

    /// Port of C# `Main` argument handling (lines 34-85) without
    /// `Environment.Exit`. No arguments → [`ToolsError::Help`] with
    /// [`BEAUTIFY_HELP`]. Destination selection reproduces
    /// Fixed `-d:` parsing: only an argument beginning with `-d:` selects a
    /// destination, and exactly the `-d:` prefix is removed. C# selected the
    /// first argument merely containing `-d:` and removed its first three
    /// characters, which could write to `-d:...` relative paths.
    pub fn run_cli(&self, args: &[String]) -> Result<BeautifyReport, ToolsError> {
        if args.is_empty() {
            return Err(ToolsError::Help(BEAUTIFY_HELP));
        }
        let source = PathBuf::from(&args[0]);
        let dest = args
            .iter()
            .find_map(|param| param.strip_prefix("-d:"))
            .map(PathBuf::from)
            .unwrap_or_else(|| source.clone());
        let comments = args.iter().any(|arg| arg == "-c");
        self.run_to(&source, &dest, comments)
    }
}

/// `BEAUTIFYXML` (44109) of the main program for a ModOps document: what stands
/// before `<ModOps>` (the author comment) moves into it, the XML declaration
/// goes, then `BeautifyXML.exe` formats the file.
pub fn beautify_modops(xml: &str) -> Result<String, ToolsError> {
    // The text is decoded already, so a declared encoding must not count.
    let xml = xml.trim_start_matches('\u{feff}').trim_start();
    let body = match xml.strip_prefix("<?xml") {
        Some(rest) => rest.split_once("?>").map_or(xml, |(_, body)| body),
        None => xml,
    };
    let mut document = Document::parse(body)?;
    // MSXML writes comments before <ModOps> into the same line, so the line
    // filter of BEAUTIFYXML drops them: no mod has its "Author:" comment.
    let top: Vec<_> = document.children(document.root()).collect();
    for node in top {
        if document.comment(node).is_some() {
            document.remove(node)?;
        }
    }
    let text = serialize_pretty(&document);
    let is_frame = |line: &&str| {
        let line = line.to_ascii_lowercase();
        ["<modops>", "</modops>", "<modops />", "<?xml "]
            .iter()
            .any(|tag| line.contains(tag))
    };
    let lines: Vec<&str> = text.lines().filter(|line| !is_frame(line)).collect();
    let framed = format!("<ModOps>\n{}\n</ModOps>", lines.join("\n"));
    let text = serialize_pretty(&Document::parse(&framed)?);
    // .NET keeps both tags of an element that was read with both.
    let empty = "<ModOps />";
    Ok(match text == empty {
        true => "<ModOps>\r\n</ModOps>".to_owned(),
        false => text,
    })
}

/// Write the ModOps document `xml` to `path` like every save of the original
/// ends: [`beautify_modops`].
pub fn write_modops(path: &Path, xml: &str) -> Result<(), ToolsError> {
    crate::common::write_atomic(path, beautify_modops(xml)?.as_bytes())
}

/// Remove every comment that does not contain `Author:` or `Autor:`.
///
/// C# `commentFile` lines 132-138: `if (!item.Value.Contains("Author:") &&
/// !item.Value.Contains("Autor:")) item.ParentNode.RemoveChild(item);`.
/// Top-level comments are included (C# `//comment()`).
pub fn remove_non_author_comments(document: &mut Document) -> Result<usize, ToolsError> {
    let comments = all_comment_nodes(document);
    let mut removed = 0;
    for comment in comments {
        let value = document.comment(comment).unwrap_or("");
        if !value.contains("Author:")
            && !value.contains("Autor:")
            && document.parent(comment).is_some()
        {
            document.remove(comment)?;
            removed += 1;
        }
    }
    Ok(removed)
}

/// Port of `commentFile`'s in-memory transformation (lines 128-185): remove
/// non-author comments, then insert localized comments after whitelisted
/// property elements. The caller saves the document.
///
/// C# reloaded the file between Main's save and commentFile; the port applies
/// the same steps to the in-memory document before its single atomic save.
pub fn comment_file(
    document: &mut Document,
    property_names: &HashSet<String>,
    translator: &HashMap<String, String>,
) -> CommentFileReport {
    let mut report = CommentFileReport::default();
    match remove_non_author_comments(document) {
        Ok(removed) => report.removed_comments = removed,
        Err(error) => {
            report
                .warnings
                .push(format!("could not remove old comments: {error}"));
            return report;
        }
    }
    let inserted = insert_localized_comments(document, property_names, translator);
    report.comments_inserted = inserted.inserted;
    report.skipped_invalid_comments = inserted.skipped_invalid;
    report.warnings.extend(inserted.warnings);
    report
}

/// C# `ReadDictionary` free function (loads a texts XML).
pub fn read_dictionary(texts_path: &Path) -> Result<HashMap<String, String>, ToolsError> {
    read_dictionary_file(texts_path)
}

/// C# `ReadProperties` free function.
pub fn read_properties(properties_path: &Path) -> Result<HashSet<String>, ToolsError> {
    read_properties_file(properties_path)
}

/// C# `translate` free function.
pub fn translate(translator: &HashMap<String, String>, guid: &str) -> String {
    crate::common::translate_text(translator, guid)
}
