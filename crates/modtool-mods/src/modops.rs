//! Lossless `<ModOps>` document model and structural validation.
//!
//! The legacy tool manipulates ModOps XML with MSXML (or plain line copies in
//! `PACKMOD`). This module uses [`modtool_core::asset_xml::Document`] for the
//! actual parsing and raw slicing (see `xmlspan`) for the exact source spelling
//! of each operation and of the document body between `<ModOps>` and
//! `</ModOps>`.
//!
//! Two kinds of input are available in the wild and both are supported:
//!
//! * per-asset project files (`<GUID> [<Name>].xml`) written by the asset
//!   splitter or `SAVEPRODUCT`: `<ModOps><ModOp GUID="…" Type="Replace"
//!   Path="/"><Asset>…</Asset></ModOp></ModOps>`, single-line or beautified;
//! * complete mod `assets.xml` files, which may contain comments, several
//!   operations and non-asset operations (`add`, `remove`, `addPrevSibling`,
//!   …).
//!
//! Parsing never rewrites the payload. Malformed structures and duplicate
//! asset definitions are reported as [`ModOpsIssue`] values instead of being
//! silently repaired. Hard XML failures (DTD, encoding, limits) surface as
//! [`ModOpsError`].

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use modtool_core::asset_xml::{
    Diagnostic, DiagnosticKind, Document, Encoding, EncodingPolicy, NodeId, NodeKind, ParseOptions,
    XmlError,
};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::guid::Guid;
use crate::xmlspan::{ElementSpan, scan_elements};

/// Parse XML text that is already decoded UTF-8 (a Rust `&str`) without
/// letting a legacy `encoding="…"` declaration reinterpret the UTF-8 bytes.
pub(crate) fn parse_utf8_document(xml: &str) -> Result<Document, XmlError> {
    let xml = xml.strip_prefix('\u{feff}').unwrap_or(xml);
    let options = ParseOptions::tolerant()
        .with_encoding(EncodingPolicy::Force(Encoding::Utf8 { bom: false }));
    Document::parse_with(xml, &options)
}

/// Compact one-line summary of validation findings for error messages and
/// CLI output.
pub fn summarize_issues(issues: &[ModOpsIssue]) -> String {
    if issues.is_empty() {
        return "no issues".to_owned();
    }
    let mut parts: Vec<String> = issues
        .iter()
        .take(4)
        .map(|issue| format!("{:?}: {}", issue.code, issue.message))
        .collect();
    if issues.len() > 4 {
        parts.push(format!("and {} more", issues.len() - 4));
    }
    parts.join("; ")
}

/// Operation types recovered from the AutoIt layer and bundled mods. Values
/// are compared ASCII-case-insensitively (`AddNextSibling`, `addNextSibling`,
/// `addnextsibling` and `replace` all occur in shipped files).
const KNOWN_OP_TYPES: &[&str] = &[
    "replace",
    "add",
    "remove",
    "addnextsibling",
    "addprevsibling",
    "merge",
    "skip",
];

/// Operation types for which the legacy writers always emitted a `Path`
/// attribute. `addNextSibling` is the documented exception: `SAVEPRODUCT` and
/// `MODCLONE` write it without `Path` (the `GUID` attribute is the anchor).
const PATH_OPERATION_TYPES: &[&str] = &["replace", "add", "remove", "addprevsibling", "merge"];

/// Fatal errors from reading/parsing a ModOps document.
#[derive(Debug, Error)]
pub enum ModOpsError {
    /// The core parser refused the input (DTD/entity declaration, encoding
    /// error, size/depth/node limit, …).
    #[error(transparent)]
    Xml(#[from] XmlError),
    /// The file could not be read.
    #[error("failed to read {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
}

/// How serious a [`ModOpsIssue`] is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Warning,
    Error,
}

/// Stable machine-readable issue taxonomy shared by validation, compilation
/// and mod-store preflight.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IssueCode {
    /// A structural/encoding diagnostic recovered by the core XML parser.
    Xml,
    /// The document has no root element.
    MissingRoot,
    /// The root element is not `<ModOps>`.
    UnexpectedRoot,
    /// An element other than `<ModOp>` appears directly under `<ModOps>`.
    UnexpectedChild,
    /// Non-whitespace text/CDATA appears directly under `<ModOps>`.
    UnexpectedText,
    /// `<ModOp>` has no `Type` attribute.
    MissingType,
    /// `<ModOp>` has no `GUID` attribute.
    MissingGuid,
    /// A GUID attribute or `<Standard><GUID>` is not a canonical decimal ID.
    InvalidGuid,
    /// `Type` is not one of the operation types seen in recovered evidence.
    UnknownModOpType,
    /// A path-taking operation has no `Path` attribute.
    MissingPath,
    /// A single `<ModOp>` embeds more than one `<Asset>`.
    MultipleAssets,
    /// An embedded `<Asset>` has no `<Values><Standard><GUID>`.
    MissingAssetGuid,
    /// `Type="Replace"` targets a different GUID than the embedded asset
    /// defines (suspicious, but the payload is preserved).
    ReplaceTargetMismatch,
    /// More than one operation defines the same asset GUID.
    DuplicateGuid,
    /// The XML tree could not be mapped to raw source slices.
    MalformedStructure,
}

/// One validation finding for a ModOps document.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModOpsIssue {
    pub severity: Severity,
    pub code: IssueCode,
    /// Human-readable description including the offending value where useful.
    pub message: String,
    /// 1-based `<ModOp>` index the issue belongs to, when applicable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub op: Option<usize>,
}

impl ModOpsIssue {
    pub fn is_error(&self) -> bool {
        self.severity == Severity::Error
    }

    pub fn is_warning(&self) -> bool {
        self.severity == Severity::Warning
    }

    fn error(code: IssueCode, op: Option<usize>, message: impl Into<String>) -> Self {
        Self {
            severity: Severity::Error,
            code,
            message: message.into(),
            op,
        }
    }

    fn warning(code: IssueCode, op: Option<usize>, message: impl Into<String>) -> Self {
        Self {
            severity: Severity::Warning,
            code,
            message: message.into(),
            op,
        }
    }
}

/// Metadata extracted from an `<Asset>` embedded in a `<ModOp>`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EmbeddedAsset {
    /// Canonical GUID from `Values/Standard/GUID`, if valid.
    pub guid: Option<Guid>,
    /// Raw text of `Values/Standard/GUID` as written (trimmed), if present.
    pub guid_raw: Option<String>,
    /// `<Asset><Template>` value, if present.
    pub template: Option<String>,
    /// `<Asset><Values><Standard><Name>` value, if present.
    pub name: Option<String>,
}

/// One `<ModOp>` operation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModOp {
    /// 1-based position among the operations of the document.
    pub index: usize,
    /// Parsed `GUID` attribute (the target asset, or the anchor for
    /// `addNextSibling`); for a comma-separated multi-asset list this is the
    /// first GUID (see [`ModOp::guids`]).
    pub guid: Option<Guid>,
    /// Every GUID of the `GUID` attribute. Anno's ModOps allow a
    /// comma-separated list of canonical decimal GUIDs to target several
    /// assets at once (the legacy `SAVEPUBLIC` companion operations emit e.g.
    /// `GUID="249965,269198,…"`); single-target operations have exactly one
    /// entry, missing/invalid attributes have none.
    pub guids: Vec<Guid>,
    /// Raw `GUID` attribute value as written.
    pub guid_raw: Option<String>,
    /// `Type` attribute value (trimmed); empty when missing.
    pub op_type: String,
    /// `Path` attribute value, when present and non-empty.
    pub path: Option<String>,
    /// Embedded `<Asset>` children in document order (usually zero or one).
    pub assets: Vec<EmbeddedAsset>,
    /// Exact source text of the `<ModOp …>…</ModOp>` element.
    pub raw: String,
}

impl ModOp {
    /// ASCII-case-insensitive operation type test (legacy files mix
    /// `Replace`/`replace`, `addNextSibling`/`addnextsibling`, …).
    pub fn is_type(&self, name: &str) -> bool {
        self.op_type.eq_ignore_ascii_case(name)
    }

    /// First embedded asset, if any.
    pub fn asset(&self) -> Option<&EmbeddedAsset> {
        self.assets.first()
    }

    /// Canonical GUID of the first embedded asset, if valid.
    pub fn asset_guid(&self) -> Option<Guid> {
        self.assets.first().and_then(|asset| asset.guid)
    }

    /// GUIDs this operation defines, mirroring the legacy duplicate check:
    /// embedded asset `Standard/GUID` values, plus the `Replace` target.
    pub fn defined_guids(&self) -> Vec<Guid> {
        let mut defined: Vec<Guid> = self.assets.iter().filter_map(|asset| asset.guid).collect();
        if self.is_type("replace") {
            for target in &self.guids {
                if !defined.contains(target) {
                    defined.push(*target);
                }
            }
        }
        defined
    }
}

/// A parsed and validated `<ModOps>` document.
#[derive(Debug, Clone)]
pub struct ModOpsDocument {
    document: Document,
    root_name: Option<String>,
    inner: String,
    ops: Vec<ModOp>,
    issues: Vec<ModOpsIssue>,
    standard_guids: Vec<Guid>,
    referenced_guids: Vec<Guid>,
}

impl ModOpsDocument {
    /// Parse XML text that is already decoded UTF-8 (for example a string
    /// produced by [`crate::compiler::wrap_asset_xml`]). Encoding declarations
    /// are ignored for decoding because the text is already Unicode.
    pub fn parse(xml: &str) -> Result<Self, ModOpsError> {
        let document = parse_utf8_document(xml)?;
        Ok(Self::from_document(document))
    }

    /// Parse raw bytes, auto-detecting BOM, UTF-16 and declared legacy
    /// encodings (the way real mod files are encoded on disk).
    pub fn parse_bytes(bytes: &[u8]) -> Result<Self, ModOpsError> {
        let document = Document::parse_bytes(bytes)?;
        Ok(Self::from_document(document))
    }

    /// Read and parse a ModOps file.
    pub fn parse_file(path: &Path) -> Result<Self, ModOpsError> {
        let bytes = fs::read(path).map_err(|source| ModOpsError::Io {
            path: path.to_path_buf(),
            source,
        })?;
        Self::parse_bytes(&bytes)
    }

    /// Validate an already parsed core DOM.
    pub fn from_document(document: Document) -> Self {
        let mut issues: Vec<ModOpsIssue> = document
            .diagnostics()
            .iter()
            .map(issue_from_core_diagnostic)
            .collect();

        let roots: Vec<NodeId> = document.root_elements().collect();
        let mut root_name = None;
        let mut inner = String::new();
        let mut ops = Vec::new();
        let mut standard_guids = Vec::new();
        let mut referenced_guids = Vec::new();

        let Some(&root) = roots.first() else {
            issues.push(ModOpsIssue::error(
                IssueCode::MissingRoot,
                None,
                "document has no root element; expected <ModOps>",
            ));
            return Self {
                document,
                root_name,
                inner,
                ops,
                issues,
                standard_guids,
                referenced_guids,
            };
        };
        let name = document.name(root).unwrap_or("").to_owned();
        root_name = Some(name.clone());
        if name != "ModOps" {
            issues.push(ModOpsIssue::error(
                IssueCode::UnexpectedRoot,
                None,
                format!("expected <ModOps> root element, found <{name}>"),
            ));
            return Self {
                document,
                root_name,
                inner,
                ops,
                issues,
                standard_guids,
                referenced_guids,
            };
        }
        if roots.len() > 1 {
            // The core parser already emits MultipleRootElements; keep the
            // first root but make the structural problem visible here too.
            if !issues
                .iter()
                .any(|issue| issue.code == IssueCode::Xml && issue.is_error())
            {
                issues.push(ModOpsIssue::error(
                    IssueCode::Xml,
                    None,
                    format!(
                        "document has {} top-level elements; expected a single <ModOps>",
                        roots.len()
                    ),
                ));
            }
        }

        // Direct children of <ModOps>: only <ModOp> elements and comments /
        // whitespace / processing instructions are meaningful.
        for child in document.children(root) {
            match document.node_kind(child) {
                Some(NodeKind::Text) | Some(NodeKind::CData) => {
                    if let Some(text) = document.text_content(child)
                        && !text.trim().is_empty()
                    {
                        issues.push(ModOpsIssue::error(
                            IssueCode::UnexpectedText,
                            None,
                            "non-whitespace text appears directly under <ModOps>",
                        ));
                    }
                }
                Some(NodeKind::Comment) | Some(NodeKind::ProcessingInstruction) => {}
                Some(NodeKind::Element) => {}
                Some(other) => {
                    issues.push(ModOpsIssue::error(
                        IssueCode::MalformedStructure,
                        None,
                        format!("unexpected {other:?} node directly under <ModOps>"),
                    ));
                }
                None => {}
            }
        }

        let source = document.source();
        match scan_elements(source) {
            Ok(spans) => {
                if let Some((root_index, root_span)) = spans
                    .iter()
                    .enumerate()
                    .find(|(_, span)| span.parent.is_none())
                {
                    if !root_span.self_closing {
                        inner = root_span.content(source).to_owned();
                    }
                    let span_children: Vec<(usize, &ElementSpan)> = spans
                        .iter()
                        .enumerate()
                        .filter(|(_, span)| span.parent == Some(root_index))
                        .collect();
                    let dom_children: Vec<NodeId> = document.child_elements(root).collect();
                    if span_children.len() != dom_children.len() {
                        issues.push(ModOpsIssue::error(
                            IssueCode::MalformedStructure,
                            None,
                            format!(
                                "could not align {} element children from the XML tree with {} scanned elements",
                                dom_children.len(),
                                span_children.len()
                            ),
                        ));
                    } else {
                        for ((_, span), node) in span_children.iter().zip(dom_children.iter()) {
                            if span.name != "ModOp" {
                                issues.push(ModOpsIssue::error(
                                    IssueCode::UnexpectedChild,
                                    None,
                                    format!(
                                        "unexpected element <{}> directly under <ModOps>; only <ModOp> is valid",
                                        span.name
                                    ),
                                ));
                                continue;
                            }
                            let index = ops.len() + 1;
                            let op = build_op(&document, *node, span, index, &mut issues);
                            ops.push(op);
                        }
                    }
                } else {
                    issues.push(ModOpsIssue::error(
                        IssueCode::MalformedStructure,
                        None,
                        "could not locate the <ModOps> root element in the source text",
                    ));
                }
            }
            Err(detail) => {
                issues.push(ModOpsIssue::error(
                    IssueCode::MalformedStructure,
                    None,
                    format!("could not map the XML tree to source markup: {detail}"),
                ));
            }
        }

        // Duplicate asset definitions: embedded Standard/GUIDs plus Replace
        // targets. List-membership operations (add/remove/addPrevSibling) may
        // legitimately target the same list GUID many times and are not
        // flagged.
        let mut definitions: BTreeMap<Guid, Vec<usize>> = BTreeMap::new();
        for op in &ops {
            for guid in op.defined_guids() {
                definitions.entry(guid).or_default().push(op.index);
            }
        }
        for (guid, occurrences) in definitions {
            if occurrences.len() > 1 {
                let list = occurrences
                    .iter()
                    .map(|index| format!("ModOp {index}"))
                    .collect::<Vec<_>>()
                    .join(", ");
                issues.push(ModOpsIssue::warning(
                    IssueCode::DuplicateGuid,
                    None,
                    format!("asset GUID {guid} is defined by more than one operation ({list})"),
                ));
            }
        }

        // GUID indexes used by the registry and by modtool.tag generation.
        for node in document.descendants(root) {
            match document.name(node) {
                Some("ModOp") => {
                    if let Some(raw) = document.attr(node, "GUID")
                        && let Ok(guids) = parse_guid_attribute(&raw)
                    {
                        referenced_guids.extend(guids);
                    }
                }
                Some("Standard") => {
                    if let Some(guid_node) = document.child(node, "GUID")
                        && let Some(text) = document.text_content(guid_node)
                        && let Ok(guid) = Guid::parse(text.trim())
                    {
                        standard_guids.push(guid);
                    }
                }
                Some("GUID") => {
                    if let Some(text) = document.text_content(node)
                        && let Ok(guid) = Guid::parse(text.trim())
                    {
                        referenced_guids.push(guid);
                    }
                }
                _ => {}
            }
        }

        Self {
            document,
            root_name,
            inner,
            ops,
            issues,
            standard_guids,
            referenced_guids,
        }
    }

    /// The parsed core DOM.
    pub fn document(&self) -> &Document {
        &self.document
    }

    /// Decoded source text.
    pub fn source(&self) -> &str {
        self.document.source()
    }

    /// Exact text between the root `<ModOps>` start tag and its closing tag.
    /// Empty for malformed documents whose structure could not be scanned.
    pub fn inner(&self) -> &str {
        &self.inner
    }

    /// Root element name, when the document has a root element.
    pub fn root_name(&self) -> Option<&str> {
        self.root_name.as_deref()
    }

    /// Valid operations in document order. Empty when the root is not
    /// `<ModOps>` or the structure could not be mapped.
    pub fn ops(&self) -> &[ModOp] {
        &self.ops
    }

    /// All validation findings (errors and warnings).
    pub fn issues(&self) -> &[ModOpsIssue] {
        &self.issues
    }

    /// Iterator over errors only.
    pub fn errors(&self) -> impl Iterator<Item = &ModOpsIssue> {
        self.issues.iter().filter(|issue| issue.is_error())
    }

    /// Iterator over warnings only.
    pub fn warnings(&self) -> impl Iterator<Item = &ModOpsIssue> {
        self.issues.iter().filter(|issue| issue.is_warning())
    }

    /// `true` when at least one error-level issue was reported.
    pub fn has_errors(&self) -> bool {
        self.issues.iter().any(ModOpsIssue::is_error)
    }

    /// `true` when no error-level issue was reported (warnings allowed).
    pub fn is_valid(&self) -> bool {
        !self.has_errors()
    }

    /// Values of `//Standard/GUID` in document order, used for the
    /// `GUIDs used:` block of `modtool.tag` (`CREATEMODTAG`).
    pub fn standard_guids(&self) -> &[Guid] {
        &self.standard_guids
    }

    /// Every canonical GUID found in a `<GUID>` element or a `ModOp/@GUID`
    /// attribute, in document order. Used to reserve IDs that a mod already
    /// references.
    pub fn referenced_guids(&self) -> &[Guid] {
        &self.referenced_guids
    }
}

fn issue_from_core_diagnostic(diagnostic: &Diagnostic) -> ModOpsIssue {
    let severity = match diagnostic.kind() {
        // Expected for legacy Windows-1252 files, and tolerated for entities
        // the Anno dialect sometimes passes through; everything else means the
        // document is not well-formed and would be rejected by strict readers.
        DiagnosticKind::EncodingFallback | DiagnosticKind::UnknownEntity => Severity::Warning,
        _ => Severity::Error,
    };
    ModOpsIssue {
        severity,
        code: IssueCode::Xml,
        message: diagnostic.to_string(),
        op: None,
    }
}

fn is_known_op_type(value: &str) -> bool {
    KNOWN_OP_TYPES
        .iter()
        .any(|known| value.eq_ignore_ascii_case(known))
}

fn requires_path(value: &str) -> bool {
    PATH_OPERATION_TYPES
        .iter()
        .any(|known| value.eq_ignore_ascii_case(known))
}

/// One GUID-list token: trim whitespace, then remove a matching pair of
/// surrounding quotes (single or double), trimming again inside. Borrowed from
/// `part`.
fn guid_token(part: &str) -> &str {
    let value = part.trim();
    let bytes = value.as_bytes();
    if bytes.len() >= 2 {
        let first = bytes[0];
        let last = bytes[bytes.len() - 1];
        if (first == b'\'' && last == b'\'') || (first == b'"' && last == b'"') {
            return value[1..value.len() - 1].trim();
        }
    }
    value
}

/// Split a `<ModOp GUID="…">` attribute into comma-separated targets for
/// tolerant readers. Trims tokens (and matching inner quotes), drops empty
/// tokens, keeps order and duplicates; does not validate numbers and never
/// matches substrings. The game's loader splits at commas without trimming
/// (`modtool-modloader/src/patch/ops.rs`); readers may be tolerant, writers
/// must not put blanks into a GUID list.
pub fn guid_list(raw: &str) -> Vec<&str> {
    raw.split(',')
        .map(guid_token)
        .filter(|token| !token.is_empty())
        .collect()
}

/// True when a ModOp `GUID` attribute names `guid` as one comma-separated
/// token.
pub fn names_guid(raw: &str, guid: &str) -> bool {
    let wanted = guid_token(guid);
    !wanted.is_empty() && raw.split(',').map(guid_token).any(|token| token == wanted)
}

/// Parse a `<ModOp GUID="…">` attribute. Anno ModOps allow a comma-separated
/// list of canonical decimal GUIDs to target several assets at once (the
/// legacy `SAVEPUBLIC` companion operations write e.g.
/// `GUID="249965,269198,…"` for `remove`/`add` on `EffectForward`). Every list
/// element must itself be canonical; empty elements, whitespace, leading zeros
/// and malformed numbers stay rejected.
fn parse_guid_attribute(raw: &str) -> Result<Vec<Guid>, ()> {
    if raw.contains(',') {
        let mut guids = Vec::new();
        for part in raw.split(',') {
            match Guid::parse(part) {
                Ok(guid) => guids.push(guid),
                Err(_) => return Err(()),
            }
        }
        if guids.len() < 2 {
            return Err(());
        }
        Ok(guids)
    } else {
        Guid::parse(raw).map(|guid| vec![guid]).map_err(|_| ())
    }
}

fn build_op(
    document: &Document,
    node: NodeId,
    span: &ElementSpan,
    index: usize,
    issues: &mut Vec<ModOpsIssue>,
) -> ModOp {
    let guid_attr = document.attr(node, "GUID").map(|value| value.into_owned());
    let (guid, guids) = match &guid_attr {
        None => {
            issues.push(ModOpsIssue::error(
                IssueCode::MissingGuid,
                Some(index),
                format!("ModOp {index}: missing GUID attribute"),
            ));
            (None, Vec::new())
        }
        Some(raw) if raw.trim().is_empty() => {
            issues.push(ModOpsIssue::error(
                IssueCode::MissingGuid,
                Some(index),
                format!("ModOp {index}: GUID attribute is empty"),
            ));
            (None, Vec::new())
        }
        Some(raw) => match parse_guid_attribute(raw) {
            Ok(parsed) => (parsed.first().copied(), parsed),
            Err(()) => {
                issues.push(ModOpsIssue::error(
                    IssueCode::InvalidGuid,
                    Some(index),
                    format!(
                        "ModOp {index}: GUID attribute {raw:?} is not a canonical decimal GUID or comma-separated GUID list"
                    ),
                ));
                (None, Vec::new())
            }
        },
    };

    let op_type = document
        .attr(node, "Type")
        .map(|value| value.trim().to_owned())
        .unwrap_or_default();
    if op_type.is_empty() {
        issues.push(ModOpsIssue::error(
            IssueCode::MissingType,
            Some(index),
            format!("ModOp {index}: missing Type attribute"),
        ));
    } else if !is_known_op_type(&op_type) {
        issues.push(ModOpsIssue::warning(
            IssueCode::UnknownModOpType,
            Some(index),
            format!(
                "ModOp {index}: unknown Type {op_type:?}; the operation is preserved as written"
            ),
        ));
    }

    let path = document
        .attr(node, "Path")
        .map(|value| value.into_owned())
        .filter(|value| !value.trim().is_empty());
    if path.is_none() && requires_path(&op_type) {
        issues.push(ModOpsIssue::warning(
            IssueCode::MissingPath,
            Some(index),
            format!("ModOp {index}: Type {op_type:?} usually carries a Path attribute"),
        ));
    }

    let mut assets = Vec::new();
    for asset_node in document
        .child_elements(node)
        .filter(|&child| document.name(child) == Some("Asset"))
    {
        let guid_raw = document
            .path_text(asset_node, &["Values", "Standard", "GUID"])
            .map(|text| text.trim().to_owned())
            .filter(|text| !text.is_empty());
        let asset_guid = match &guid_raw {
            None => {
                issues.push(ModOpsIssue::warning(
                    IssueCode::MissingAssetGuid,
                    Some(index),
                    format!("ModOp {index}: embedded <Asset> has no Values/Standard/GUID"),
                ));
                None
            }
            Some(raw) => match Guid::parse(raw) {
                Ok(guid) => Some(guid),
                Err(_) => {
                    issues.push(ModOpsIssue::error(
                        IssueCode::InvalidGuid,
                        Some(index),
                        format!(
                            "ModOp {index}: embedded Asset Values/Standard/GUID {raw:?} is not a canonical decimal GUID"
                        ),
                    ));
                    None
                }
            },
        };
        let template = document
            .child_text(asset_node, "Template")
            .map(|text| text.trim().to_owned())
            .filter(|text| !text.is_empty());
        let name = document
            .path_text(asset_node, &["Values", "Standard", "Name"])
            .map(|text| text.into_owned());
        assets.push(EmbeddedAsset {
            guid: asset_guid,
            guid_raw,
            template,
            name,
        });
    }
    if assets.len() > 1 {
        issues.push(ModOpsIssue::warning(
            IssueCode::MultipleAssets,
            Some(index),
            format!(
                "ModOp {index}: embeds {} <Asset> elements; the legacy format expects at most one",
                assets.len()
            ),
        ));
    }

    let raw = span.raw(document.source()).to_owned();
    let op = ModOp {
        index,
        guid,
        guids,
        guid_raw: guid_attr,
        op_type,
        path,
        assets,
        raw,
    };

    if op.is_type("replace")
        && let [target] = op.guids.as_slice()
        && let Some(asset_guid) = op.asset_guid()
        && *target != asset_guid
    {
        issues.push(ModOpsIssue::warning(
            IssueCode::ReplaceTargetMismatch,
            Some(index),
            format!("ModOp {index}: Replace targets GUID {target} but embeds asset {asset_guid}"),
        ));
    }

    op
}
