//! Shared infrastructure for the helper-tool ports.
//!
//! This module contains the error type, safe file I/O, C#-compatible text and
//! line helpers, and the cross-document import used by all three tools. The
//! C# originals are grouped in `_research/extracted/ilspy/`:
//!
//! | C# helper | Lines | Rust replacement |
//! |---|---|---|
//! | `AssetFix.DocumentExtensions.ToXmlDocument` / `ToXDocument` | AssetFix 34-47 | not needed: the tolerant DOM edits in place instead of round-tripping `XDocument` <-> `XmlDocument` |
//! | `XmlNode.InnerText` (whitespace-normalised) | implicit everywhere | [`csharp_inner_text`] |
//! | `XmlDocument.ImportNode(node, deep: true)` | AssetFix 400, WatchDog 180, 289, 326, 477 | [`import_node`] |
//! | `Environment.NewLine` / `File.WriteAllLines` / `ReadAllLines` | AssetFix 268, WatchDog 311, 422 | [`write_csharp_lines`], [`read_csharp_lines`] |
//! | `FileInfo.CopyTo` (WatchDog `CopyAll`) | WatchDog 120-148 | [`copy_tree`] |
//! | C#-style `ToString`/`Clear` etc. | - | safe atomic writes in [`write_atomic`] |
//!
//! The original tools run with the working directory set to `ModTool\bin` and
//! hard-code `..\source_xml`, `..\res`, `..\EditorFiles`, `..\new_mods`,
//! `..\Temp` and output files such as `splines.txt`, `collection.xml` and
//! `WD.result`, `WD.finish`. Every Rust API in this crate takes explicit paths
//! instead (see [`crate::assetfix::AssetFixLayout`],
//! [`crate::watchdog::WatchDogLayout`] and the `BeautifyXml` methods).

use std::collections::HashMap;
use std::collections::HashSet;
use std::fs;
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use modtool_core::asset_xml::{Document, NodeId, NodeKind, XmlError};
use thiserror::Error;

/// Unified structured error for all three helper-tool ports.
///
/// The variants deliberately distinguish user-facing input problems
/// (`MissingInput`, `MissingElement`, `UnsafePath`, ...) from I/O and XML
/// failures. The original executables either let exceptions escape (killing
/// the process) or printed a single line and exited with code 1/2; the Rust
/// API returns this enum instead.
#[derive(Debug, Error)]
pub enum ToolsError {
    #[error("I/O error at {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("XML error in {path}: {source}")]
    XmlFile {
        path: PathBuf,
        #[source]
        source: XmlError,
    },
    #[error("XML error: {0}")]
    Xml(#[from] XmlError),
    #[error("required input is missing: {0}")]
    MissingInput(PathBuf),
    #[error("required directory is missing: {0}")]
    MissingDirectory(PathBuf),
    #[error("required element is missing in {context}: {element}")]
    MissingElement { context: String, element: String },
    #[error("expected a file but found a directory: {0}")]
    NotAFile(PathBuf),
    #[error("refusing unsafe path: {0}")]
    UnsafePath(String),
    #[error("output already exists (pass -y / set overwrite to replace it): {0}")]
    OutputExists(PathBuf),
    #[error("cannot process {path:?}: {message}")]
    Data {
        path: Option<PathBuf>,
        message: String,
    },
    #[error("XPath error in {expression:?}: {message}")]
    XPath { expression: String, message: String },
    #[error("unsupported XPath construct in {expression:?}: {message}")]
    UnsupportedXPath { expression: String, message: String },
    #[error("unknown command: {0}")]
    UnknownCommand(String),
    #[error("invalid command arguments: {0}")]
    InvalidArguments(String),
    #[error("{0}")]
    Help(&'static str),
    #[error(
        "AssetFix: no merge path for {asset}: template {template:?} is not in fixlist and no BaseAssetGUID base asset was found"
    )]
    NoMergePath { asset: PathBuf, template: String },
    #[error("unknown comparison operator: {0:?}")]
    InvalidComparison(String),
    #[error("cannot compose: {0}")]
    Compose(String),
}

impl ToolsError {
    pub fn io(path: impl Into<PathBuf>, source: std::io::Error) -> Self {
        Self::Io {
            path: path.into(),
            source,
        }
    }

    pub fn data(path: Option<PathBuf>, message: impl Into<String>) -> Self {
        Self::Data {
            path,
            message: message.into(),
        }
    }

    pub fn missing_element(context: impl Into<String>, element: impl Into<String>) -> Self {
        Self::MissingElement {
            context: context.into(),
            element: element.into(),
        }
    }
}

// ---------------------------------------------------------------------------
// Safe file I/O
// ---------------------------------------------------------------------------

/// Read a required input file, returning a structured error when it is absent.
pub fn read_input(path: &Path) -> Result<Vec<u8>, ToolsError> {
    if path.is_dir() {
        return Err(ToolsError::NotAFile(path.to_path_buf()));
    }
    let bytes = fs::read(path).map_err(|source| ToolsError::io(path, source))?;
    Ok(bytes)
}

/// Read a required input file as UTF-8 text (BOM stripped).
pub fn read_input_text(path: &Path) -> Result<String, ToolsError> {
    let bytes = read_input(path)?;
    let text = String::from_utf8(bytes).map_err(|error| {
        ToolsError::data(Some(path.to_path_buf()), format!("not UTF-8: {error}"))
    })?;
    Ok(text.strip_prefix('\u{feff}').unwrap_or(&text).to_owned())
}

/// Read and parse an XML input with the tolerant DOM (matching the project's
/// other ports). `Diagnostic`s are available on the returned document.
pub fn read_document(path: &Path) -> Result<Document, ToolsError> {
    let bytes = read_input(path)?;
    Document::parse_bytes(&bytes).map_err(|source| ToolsError::XmlFile {
        path: path.to_path_buf(),
        source,
    })
}

/// Read a game/mod texts XML (`texts_<lang>.xml`) into `GUID -> Text`.
///
/// C# `ReadDictionary` (AssetFix 689-700, BeautifyXML 106-117, WatchDog
/// 740-751) used `Dictionary.Add`, which threw on duplicate GUIDs. The port
/// uses the shared `legacy_split::read_translator` (last value wins) and
/// skips malformed entries instead of crashing.
pub fn read_dictionary_file(path: &Path) -> Result<HashMap<String, String>, ToolsError> {
    let document = read_document(path)?;
    Ok(modtool_anno::legacy_split::read_translator(&document))
}

/// Read `properties.xml` and collect element names whose C# `InnerText` equals
/// `"0"` (C# `ReadProperties`: AssetFix 851-868, BeautifyXML 87-104).
pub fn read_properties_file(path: &Path) -> Result<HashSet<String>, ToolsError> {
    let document = read_document(path)?;
    Ok(modtool_anno::legacy_split::read_property_names(&document))
}

/// C# `translate(guid)` (AssetFix 702-709, BeautifyXML 119-126, WatchDog
/// 753-760): translated text or `""` when the GUID is unknown.
pub fn translate_text(translator: &HashMap<String, String>, guid: &str) -> String {
    translator.get(guid).cloned().unwrap_or_default()
}

/// Parse bytes with the tolerant DOM and attach `path` to errors.
pub fn parse_document_bytes(path: &Path, bytes: &[u8]) -> Result<Document, ToolsError> {
    Document::parse_bytes(bytes).map_err(|source| ToolsError::XmlFile {
        path: path.to_path_buf(),
        source,
    })
}

/// Reject a document that the tolerant parser could only recover with
/// diagnostics. Operations whose C# implementation treated a load failure as a
/// control-flow outcome (`AddModToPck` ERR1, Compose's language-file catch,
/// CreateCollection, FindByTarget, opening a collection) use this to keep the
/// original failure semantics instead of silently operating on repaired XML.
pub fn require_well_formed(path: &Path, document: &Document) -> Result<(), ToolsError> {
    if document.is_well_formed() {
        Ok(())
    } else {
        let first = document
            .diagnostics()
            .first()
            .map(|diagnostic| format!("{:?}", diagnostic.kind()))
            .unwrap_or_else(|| "unknown".to_owned());
        Err(ToolsError::data(
            Some(path.to_path_buf()),
            format!(
                "malformed XML (first recovery diagnostic: {first}); C# XmlDocument.Load would have failed"
            ),
        ))
    }
}

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Atomically replace `path` with `bytes` (write a sibling temporary file, then
/// rename it over the destination). Parent directories are created.
///
/// C# `XmlDocument.Save(path)` truncates the destination before serialization;
/// a failure mid-write could leave a truncated file. The Rust ports write the
/// complete output first and only then swap it into place, so a failed save
/// never destroys the previous file.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), ToolsError> {
    validate_output_file_path(path)?;
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."));
    fs::create_dir_all(&parent).map_err(|source| ToolsError::io(&parent, source))?;
    let file_name = path.file_name().ok_or_else(|| {
        ToolsError::UnsafePath(format!("output has no file name: {}", path.display()))
    })?;
    let counter = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let temp_name = format!(
        ".{}.tmp-{}-{}",
        file_name.to_string_lossy(),
        std::process::id(),
        counter
    );
    let temp_path = parent.join(temp_name);
    let write_result = (|| -> std::io::Result<()> {
        let mut file = fs::File::create(&temp_path)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        Ok(())
    })();
    if let Err(source) = write_result {
        let _ = fs::remove_file(&temp_path);
        return Err(ToolsError::io(temp_path, source));
    }
    if let Err(source) = fs::rename(&temp_path, path) {
        let _ = fs::remove_file(&temp_path);
        return Err(ToolsError::io(path, source));
    }
    Ok(())
}

/// Validate that an output path names a regular file destination (not a
/// directory, not a filesystem root, non-empty).
pub fn validate_output_file_path(path: &Path) -> Result<(), ToolsError> {
    if path.as_os_str().is_empty() {
        return Err(ToolsError::UnsafePath("empty output path".to_owned()));
    }
    if path.parent().is_none() {
        return Err(ToolsError::UnsafePath(format!(
            "{} is a filesystem root",
            path.display()
        )));
    }
    if path.is_dir() {
        return Err(ToolsError::UnsafePath(format!(
            "{} is a directory",
            path.display()
        )));
    }
    Ok(())
}

/// Refuse to write to any input file (or its directory). Comparison is done
/// lexically and, when paths exist, through canonicalization. This replaces the
/// C# behaviour where `targetFile` was blindly overwritten even if it was the
/// source asset or a lexicon resource.
pub fn ensure_output_not_input(output: &Path, inputs: &[&Path]) -> Result<(), ToolsError> {
    validate_output_file_path(output)?;
    let output_abs = absolute_lexical(output);
    let output_canonical = fs::canonicalize(output).ok();
    for input in inputs {
        if input.as_os_str().is_empty() {
            continue;
        }
        if let (Some(output_abs), Some(input_abs)) = (&output_abs, absolute_lexical(input))
            && output_abs == &input_abs
        {
            return Err(ToolsError::UnsafePath(format!(
                "output {} would overwrite input {}",
                output.display(),
                input.display()
            )));
        }
        if let (Some(output_canonical), Ok(input_canonical)) =
            (&output_canonical, fs::canonicalize(input))
            && output_canonical == &input_canonical
        {
            return Err(ToolsError::UnsafePath(format!(
                "output {} would overwrite input {}",
                output.display(),
                input.display()
            )));
        }
    }
    Ok(())
}

/// Lexically normalize a path to an absolute path (no filesystem access).
pub fn absolute_lexical(path: &Path) -> Option<PathBuf> {
    if path.as_os_str().is_empty() {
        return None;
    }
    let absolute = std::path::absolute(path).ok()?;
    let mut normalized = PathBuf::new();
    for component in absolute.components() {
        match component {
            Component::Prefix(prefix) => normalized.push(prefix.as_os_str()),
            Component::RootDir => normalized.push(Component::RootDir.as_os_str()),
            Component::CurDir => {}
            Component::ParentDir => {
                normalized.pop();
            }
            Component::Normal(part) => normalized.push(part),
        }
    }
    Some(normalized)
}

/// `true` when `path` is a filesystem root, the current working directory or an
/// ancestor of it. Used before destructive/replacing operations.
pub fn is_dangerous_deletion_target(path: &Path) -> Option<String> {
    let abs = absolute_lexical(path)?;
    if abs.parent().is_none() {
        return Some(format!("{} is a filesystem root", abs.display()));
    }
    if let Ok(cwd) = std::env::current_dir()
        && let Some(cwd) = absolute_lexical(&cwd)
        && cwd.starts_with(&abs)
    {
        return Some(format!(
            "{} is the current working directory or one of its ancestors",
            abs.display()
        ));
    }
    None
}

/// `true` when `inner` equals `outer` or lies beneath it. Checks both lexical
/// normalization and canonical paths.
pub fn path_is_within(inner: &Path, outer: &Path) -> bool {
    let inner_abs = absolute_lexical(inner);
    let outer_abs = absolute_lexical(outer);
    if let (Some(inner_abs), Some(outer_abs)) = (&inner_abs, &outer_abs)
        && inner_abs.starts_with(outer_abs)
    {
        return true;
    }
    if let (Ok(inner_canon), Ok(outer_canon)) = (fs::canonicalize(inner), fs::canonicalize(outer))
        && inner_canon.starts_with(outer_canon)
    {
        return true;
    }
    false
}

// ---------------------------------------------------------------------------
// C# line and text helpers
// ---------------------------------------------------------------------------

/// Split text the way `File.ReadAllLines` does: strip a leading UTF-8 BOM,
/// split on CRLF, LF or a lone CR, and do not add a trailing empty line for a
/// final newline.
pub fn read_csharp_lines(text: &str) -> Vec<String> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut lines = Vec::new();
    let mut current = String::new();
    let mut characters = text.chars().peekable();
    while let Some(character) = characters.next() {
        match character {
            '\r' => {
                if characters.peek() == Some(&'\n') {
                    characters.next();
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

/// `File.ReadAllLines(path)` with structured errors.
pub fn read_csharp_lines_file(path: &Path) -> Result<Vec<String>, ToolsError> {
    let bytes = read_input(path)?;
    let text = String::from_utf8(bytes).map_err(|error| {
        ToolsError::data(Some(path.to_path_buf()), format!("not UTF-8 text: {error}"))
    })?;
    Ok(read_csharp_lines(&text))
}

/// Bytes written by `File.WriteAllLines(path, lines)` on Windows: UTF-8
/// without BOM, each line followed by CRLF, and an empty file for no lines.
pub fn write_csharp_lines_bytes(lines: &[String]) -> Vec<u8> {
    let mut out = Vec::new();
    for line in lines {
        out.extend_from_slice(line.as_bytes());
        out.extend_from_slice(b"\r\n");
    }
    out
}

/// Write `File.WriteAllLines`-compatible bytes atomically.
pub fn write_csharp_lines(path: &Path, lines: &[String]) -> Result<(), ToolsError> {
    write_atomic(path, &write_csharp_lines_bytes(lines))
}

/// `File.AppendAllText` with CRLF lines.
pub fn append_csharp_lines(path: &Path, lines: &[String]) -> Result<(), ToolsError> {
    let existing = if path.exists() {
        fs::read(path).map_err(|source| ToolsError::io(path, source))?
    } else {
        Vec::new()
    };
    let mut bytes = existing;
    for line in lines {
        bytes.extend_from_slice(line.as_bytes());
        bytes.extend_from_slice(b"\r\n");
    }
    write_atomic(path, &bytes)
}

/// `File.AppendAllText(path, text)`.
pub fn append_text(path: &Path, text: &str) -> Result<(), ToolsError> {
    let mut bytes = if path.exists() {
        fs::read(path).map_err(|source| ToolsError::io(path, source))?
    } else {
        Vec::new()
    };
    bytes.extend_from_slice(text.as_bytes());
    write_atomic(path, &bytes)
}

/// C# `string.Split(';')`: preserves empty entries.
pub fn split_semicolon(line: &str) -> Vec<&str> {
    line.split(';').collect()
}

// ---------------------------------------------------------------------------
// DOM helpers
// ---------------------------------------------------------------------------

/// `true` for text consisting only of XML whitespace. `XmlDocument.Load` with
/// the default `PreserveWhitespace = false` removes such nodes; helpers below
/// treat them as absent.
pub fn is_insignificant_whitespace(text: &str) -> bool {
    text.chars().all(|c| matches!(c, ' ' | '\t' | '\r' | '\n'))
}

/// All elements in document order, including the root element.
pub fn all_elements(document: &Document) -> Vec<NodeId> {
    let mut out = Vec::new();
    if let Some(root) = document.root_element() {
        out.push(root);
        out.extend(
            document
                .descendants(root)
                .filter(|&node| document.node_kind(node) == Some(NodeKind::Element)),
        );
    }
    out
}

/// All nodes below the document node in document order (root element, comments,
/// processing instructions and descendants). Used where C# `//*` or
/// `//comment()` is evaluated on the document.
pub fn all_nodes(document: &Document) -> Vec<NodeId> {
    let mut out = Vec::new();
    for child in document.children(document.root()) {
        out.push(child);
        if document.node_kind(child) == Some(NodeKind::Element) {
            out.extend(document.descendants(child));
        }
    }
    out
}

/// All comment nodes anywhere in the document, including comments before and
/// after the root element.
pub fn all_comment_nodes(document: &Document) -> Vec<NodeId> {
    all_nodes(document)
        .into_iter()
        .filter(|&node| document.node_kind(node) == Some(NodeKind::Comment))
        .collect()
}

/// C# `XmlNode.InnerText` as produced by `XmlDocument.Load` with the default
/// `PreserveWhitespace = false`: concatenates text/CDATA descendants while
/// ignoring whitespace-only text nodes (which the C# DOM removed on load).
/// Comments and processing instructions are excluded. For a Text or CData node
/// the node's own value is returned.
pub fn csharp_inner_text(document: &Document, node: NodeId) -> String {
    let mut text = String::new();
    match document.node_kind(node) {
        Some(NodeKind::Text) | Some(NodeKind::CData) => {
            text.push_str(&document.text_content(node).unwrap_or_default());
        }
        Some(NodeKind::Element) => {
            for descendant in document.descendants(node) {
                match document.node_kind(descendant) {
                    Some(NodeKind::Text) => {
                        let value = document.text_content(descendant).unwrap_or_default();
                        if !is_insignificant_whitespace(&value) {
                            text.push_str(&value);
                        }
                    }
                    Some(NodeKind::CData) => {
                        text.push_str(&document.text_content(descendant).unwrap_or_default());
                    }
                    _ => {}
                }
            }
        }
        _ => {}
    }
    text
}

/// C# `element.InnerXml.Contains(needle)` approximation for checks against
/// `<k>` siblings in world-map files: searches text, descendant element names,
/// descendant attribute names/values, comments and raw markup inside `node`,
/// excluding the node's own name and attributes.
pub fn inner_xml_contains(document: &Document, node: NodeId, needle: &str) -> bool {
    if needle.is_empty() {
        return true;
    }
    for child in document.children(node) {
        if node_kind_contains(document, child, needle) {
            return true;
        }
    }
    false
}

fn node_kind_contains(document: &Document, node: NodeId, needle: &str) -> bool {
    match document.node_kind(node) {
        Some(NodeKind::Element) => {
            if document
                .name(node)
                .is_some_and(|name| name.contains(needle))
            {
                return true;
            }
            for attribute in document.attrs(node) {
                if attribute.name().contains(needle) || attribute.value().contains(needle) {
                    return true;
                }
            }
            for child in document.children(node) {
                if node_kind_contains(document, child, needle) {
                    return true;
                }
            }
            false
        }
        Some(NodeKind::Text) | Some(NodeKind::CData) | Some(NodeKind::Comment) => {
            document
                .text_content(node)
                .is_some_and(|text| text.contains(needle))
                || document
                    .comment(node)
                    .is_some_and(|text| text.contains(needle))
        }
        Some(NodeKind::ProcessingInstruction) => document
            .processing_instruction(node)
            .is_some_and(|(target, data)| target.contains(needle) || data.contains(needle)),
        Some(NodeKind::StrayEndTag) | Some(NodeKind::RawMarkup) => document
            .raw_markup(node)
            .is_some_and(|markup| markup.contains(needle)),
        _ => false,
    }
}

/// `true` when `node` has any direct child other than character data. Mirrors
/// C# `InnerXml.Contains("<")`: child elements, comments, PIs and CDATA make it
/// true; plain text (entity-escaped in `InnerXml`) does not.
pub fn has_child_markup(document: &Document, node: NodeId) -> bool {
    document
        .children(node)
        .any(|child| document.node_kind(child) != Some(NodeKind::Text))
}

/// True when any child of `node` is a non-whitespace text node.
pub fn has_significant_text(document: &Document, node: NodeId) -> bool {
    document.children(node).any(|child| {
        document.node_kind(child) == Some(NodeKind::Text)
            && !document
                .text_content(child)
                .is_some_and(|text| is_insignificant_whitespace(&text))
    })
}

/// Find the first direct child of `parent` named `name`.
pub fn child_element(document: &Document, parent: NodeId, name: &str) -> Option<NodeId> {
    document.child(parent, name)
}

/// Find the first element named `name` anywhere in the document (C# `//Name` on
/// the document root).
pub fn first_element_named(document: &Document, name: &str) -> Option<NodeId> {
    let root = document.root_element()?;
    std::iter::once(root)
        .chain(document.descendants(root))
        .find(|&node| {
            document.node_kind(node) == Some(NodeKind::Element) && document.name(node) == Some(name)
        })
}

/// Find the first descendant element named `name` inside a subtree, including
/// the subtree root itself. Mirrors `//Name` evaluated on a detached clone.
pub fn first_in_subtree_named(document: &Document, base: NodeId, name: &str) -> Option<NodeId> {
    std::iter::once(base)
        .chain(document.descendants(base))
        .find(|&node| {
            document.node_kind(node) == Some(NodeKind::Element) && document.name(node) == Some(name)
        })
}

/// Descendant elements of `base` with `name`, in document order.
pub fn descendants_named_inclusive<'a>(
    document: &'a Document,
    base: NodeId,
    name: &'a str,
) -> impl Iterator<Item = NodeId> + 'a {
    std::iter::once(base)
        .chain(document.descendants(base))
        .filter(move |&node| {
            document.node_kind(node) == Some(NodeKind::Element) && document.name(node) == Some(name)
        })
}

/// Previous sibling that `XmlDocument` (whitespace stripped) would expose:
/// skip whitespace-only text nodes, return the previous element/comment/other
/// node, or `None` at the start of the parent's children.
pub fn previous_csharp_sibling(document: &Document, node: NodeId) -> Option<NodeId> {
    let mut current = document.prev_sibling(node);
    while let Some(candidate) = current {
        match document.node_kind(candidate) {
            Some(NodeKind::Text) => {
                let whitespace = document
                    .text_content(candidate)
                    .is_some_and(|text| is_insignificant_whitespace(&text));
                if whitespace {
                    current = document.prev_sibling(candidate);
                    continue;
                }
                return Some(candidate);
            }
            _ => return Some(candidate),
        }
    }
    None
}

/// Deep-import a node from `source` into `target` (C# `ImportNode(deep:true)`).
///
/// Whitespace-only text nodes are skipped because the C# DOM had already
/// dropped them on load. Comments and non-whitespace text are preserved.
/// Processing instructions are skipped (the tolerant DOM has no constructor for
/// new PIs); the old tools do not put PIs in generated ModOps/collection data.
pub fn import_node(
    target: &mut Document,
    source: &Document,
    node: NodeId,
) -> Result<Option<NodeId>, XmlError> {
    match source.node_kind(node) {
        Some(NodeKind::Element) => {
            let Some(name) = source.name(node) else {
                return Ok(None);
            };
            let created = target.new_element(name)?;
            for attribute in source.attrs(node) {
                target.set_attr(created, attribute.name(), &attribute.value())?;
            }
            for child in source.children(node) {
                if let Some(cloned) = import_node(target, source, child)? {
                    target.append_child(created, cloned)?;
                }
            }
            Ok(Some(created))
        }
        Some(NodeKind::Text) => {
            let text = source.text_content(node).unwrap_or_default();
            if is_insignificant_whitespace(&text) {
                return Ok(None);
            }
            Ok(Some(target.new_text(&text)))
        }
        Some(NodeKind::CData) => Ok(Some(
            target.new_cdata(&source.text_content(node).unwrap_or_default()),
        )),
        Some(NodeKind::Comment) => {
            let content = source.comment(node).unwrap_or("");
            match target.new_comment(content) {
                Ok(comment) => Ok(Some(comment)),
                // C# ImportNode would preserve the comment; invalid comment
                // content cannot exist in a well-formed source document.
                Err(_) => Ok(None),
            }
        }
        _ => Ok(None),
    }
}

/// Import all children of `source_parent` into `target_parent`.
pub fn import_children(
    target: &mut Document,
    source: &Document,
    source_parent: NodeId,
    target_parent: NodeId,
) -> Result<(), XmlError> {
    for child in source.children(source_parent) {
        if let Some(cloned) = import_node(target, source, child)? {
            target.append_child(target_parent, cloned)?;
        }
    }
    Ok(())
}

/// Check that every output path is distinct from every input path. Used for
/// multi-output operations.
pub fn ensure_outputs_not_inputs(outputs: &[&Path], inputs: &[&Path]) -> Result<(), ToolsError> {
    for output in outputs {
        ensure_output_not_input(output, inputs)?;
    }
    Ok(())
}

/// Find a file in `dir` matching a Windows `Directory.GetFiles` pattern of the
/// form `<prefix>*.xml` (used by AssetFix's BaseAssetGUID lookup). Only a
/// literal prefix and the `.xml` suffix are supported; comparison is
/// case-insensitive like Windows, and results are sorted deterministically.
pub fn find_prefixed_xml(dir: &Path, prefix: &str) -> Result<Vec<PathBuf>, ToolsError> {
    if !dir.is_dir() {
        return Err(ToolsError::MissingDirectory(dir.to_path_buf()));
    }
    let prefix_lower = prefix.to_ascii_lowercase();
    let mut matches = Vec::new();
    for entry in fs::read_dir(dir).map_err(|source| ToolsError::io(dir, source))? {
        let entry = entry.map_err(|source| ToolsError::io(dir, source))?;
        let file_name = entry.file_name();
        let Some(name) = file_name.to_str() else {
            continue;
        };
        let lower = name.to_ascii_lowercase();
        if lower.starts_with(&prefix_lower) && lower.ends_with(".xml") && entry.path().is_file() {
            matches.push(entry.path());
        }
    }
    matches.sort_by(|left, right| {
        left.file_name()
            .map(|name| name.to_string_lossy().to_ascii_lowercase())
            .cmp(
                &right
                    .file_name()
                    .map(|name| name.to_string_lossy().to_ascii_lowercase()),
            )
    });
    Ok(matches)
}

/// Recursively copy a directory the way WatchDog `CopyAll` did, with two
/// deliberate fixes: deterministic traversal and reported failures instead of
/// silent `catch {}` swallowing.
///
/// Reproduced legacy behaviour:
/// * top-level files are only overwritten when `force` is true (unless the
///   destination does not exist);
/// * recursive calls always behave as `force = true`, so files in nested
///   directories are overwritten even when the outer call used `force = false`;
/// * `verbose` only logs top-level files because recursive calls passed
///   `verbose: false`.
///
/// Safety: copying a directory into itself or into one of its descendants is
/// refused (the C# code would recurse forever).
#[derive(Debug, Clone, Default, serde::Serialize)]
pub struct CopyReport {
    pub files_copied: usize,
    pub files_skipped_existing: usize,
    pub files_failed: usize,
    pub directories_created: usize,
    /// Console lines the C# tool would have printed for `verbose = true`.
    pub log: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
}

pub fn copy_tree(
    source: &Path,
    target: &Path,
    verbose: bool,
    force: bool,
) -> Result<CopyReport, ToolsError> {
    if !source.is_dir() {
        return Err(ToolsError::MissingDirectory(source.to_path_buf()));
    }
    if path_is_within(target, source) {
        return Err(ToolsError::UnsafePath(format!(
            "refusing to copy {} into its own subtree {}",
            source.display(),
            target.display()
        )));
    }
    if target.exists() && !target.is_dir() {
        return Err(ToolsError::UnsafePath(format!(
            "copy target {} exists and is not a directory",
            target.display()
        )));
    }
    let mut report = CopyReport::default();
    copy_tree_inner(source, target, verbose, force, &mut report)?;
    Ok(report)
}

fn copy_tree_inner(
    source: &Path,
    target: &Path,
    verbose: bool,
    force: bool,
    report: &mut CopyReport,
) -> Result<(), ToolsError> {
    if target.exists() && !target.is_dir() {
        return Err(ToolsError::UnsafePath(format!(
            "copy target {} exists and is not a directory",
            target.display()
        )));
    }
    if !target.exists() {
        fs::create_dir_all(target).map_err(|error| ToolsError::io(target, error))?;
        report.directories_created += 1;
    }

    let mut files = Vec::new();
    let mut directories = Vec::new();
    for entry in fs::read_dir(source).map_err(|error| ToolsError::io(source, error))? {
        let entry = entry.map_err(|error| ToolsError::io(source, error))?;
        let file_type = entry
            .file_type()
            .map_err(|error| ToolsError::io(entry.path(), error))?;
        if file_type.is_dir() {
            directories.push(entry.path());
        } else if file_type.is_file() {
            files.push(entry.path());
        }
    }
    files.sort_by_key(|path| path.file_name().map(|name| name.to_os_string()));
    directories.sort_by_key(|path| path.file_name().map(|name| name.to_os_string()));

    for file in files {
        let Some(name) = file.file_name() else {
            continue;
        };
        let destination = target.join(name);
        if verbose {
            report.log.push(format!(
                "Copying {}\\{}",
                target.display(),
                name.to_string_lossy()
            ));
        }
        if destination.exists() && !force {
            report.files_skipped_existing += 1;
            if verbose {
                report
                    .log
                    .push(format!("{} already exists.", name.to_string_lossy()));
            }
            continue;
        }
        match fs::copy(&file, &destination) {
            Ok(_) => report.files_copied += 1,
            Err(error) => {
                // C# caught every exception here and (when verbose) printed
                // "{1} already exists."; the port keeps going but records the
                // real error in `warnings`.
                report.files_failed += 1;
                if verbose {
                    report
                        .log
                        .push(format!("{} already exists.", name.to_string_lossy()));
                }
                report.warnings.push(format!(
                    "copy {} -> {} failed: {error}",
                    file.display(),
                    destination.display()
                ));
            }
        }
    }

    for directory in directories {
        let Some(name) = directory.file_name() else {
            continue;
        };
        let target_subdir = target.join(name);
        copy_tree_inner(&directory, &target_subdir, false, true, report)?;
    }
    Ok(())
}

/// Collect the modified comments used by AssetFix `-c` and BeautifyXML `-c`.
///
/// This is the shared, bug-fixed version of the comment insertion loop in
/// `AssetFix.formatXML` (lines 764-810) and `BeautifyXML.commentFile`
/// (lines 139-183). C# inserted stale `newChild` comments when `CreateComment`
/// threw for an invalid comment; the port skips that element and records a
/// warning instead. Sanitization is delegated to
/// [`modtool_anno::legacy_split::sanitize_comment_text`] so both ports use the
/// same rules. That shared sanitizer now fixes the C# one-pass
/// `Replace("--", "-")` defect: runs of three or more hyphens are collapsed
/// until no `--` remains, so the intended comment is emitted rather than
/// rejected as illegal XML.
pub fn insert_localized_comments(
    document: &mut Document,
    property_names: &HashSet<String>,
    translator: &std::collections::HashMap<String, String>,
) -> InsertedComments {
    let mut report = InsertedComments::default();
    let elements = all_elements(document);
    for element in elements {
        let Some(name) = document.name(element).map(str::to_owned) else {
            continue;
        };
        if !property_names.contains(&name) {
            continue;
        }
        if has_child_markup(document, element) {
            continue;
        }
        let inner_text = csharp_inner_text(document, element);
        let Some(translation) = translator.get(&inner_text) else {
            continue;
        };
        // C# `text.Length <= 3` on UTF-16 code units.
        if translation.encode_utf16().count() <= 3 {
            continue;
        }
        let comment_text = modtool_anno::legacy_split::sanitize_comment_text(translation);
        let Ok(comment) = document.new_comment(&comment_text) else {
            report.skipped_invalid += 1;
            report
                .warnings
                .push(format!("skipped invalid XML comment text {comment_text:?}"));
            continue;
        };
        let Some(parent) = document.parent(element) else {
            continue;
        };
        match document.insert_after(parent, element, comment) {
            Ok(()) => report.inserted += 1,
            Err(error) => {
                report.skipped_invalid += 1;
                report
                    .warnings
                    .push(format!("could not insert comment after <{name}>: {error}"));
            }
        }
    }
    report
}

/// Result of [`insert_localized_comments`].
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize)]
pub struct InsertedComments {
    pub inserted: usize,
    pub skipped_invalid: usize,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
}

/// Count occurrences of a string in all comments of a document (used for
/// diagnostics/tests where C# used `//comment()`).
pub fn comment_values(document: &Document) -> Vec<String> {
    all_comment_nodes(document)
        .into_iter()
        .filter_map(|node| document.comment(node).map(str::to_owned))
        .collect()
}

// Shared dictionary/property readers from the AssetSplit port. AssetFix and
// WatchDog use the same `//Texts/Text` / `InnerText == "0"` rules.
pub use modtool_anno::legacy_split::{read_property_names, read_translator};
