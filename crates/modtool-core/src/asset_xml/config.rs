//! Parsing configuration, hard limits, diagnostic types and metadata enums.

use std::fmt;

/// Text encoding of a parsed document.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Encoding {
    /// UTF-8, with or without a leading BOM.
    Utf8 { bom: bool },
    /// UTF-16 little endian, with or without a leading BOM.
    Utf16Le { bom: bool },
    /// UTF-16 big endian, with or without a leading BOM.
    Utf16Be { bom: bool },
    /// Windows-1252 (a superset of ISO-8859-1; also used for the legacy
    /// ISO-8859-1 spelling found in Anno data). Undefined C1 bytes are mapped
    /// bijectively to the corresponding control characters so bytes round-trip.
    Windows1252,
}

impl Default for Encoding {
    fn default() -> Self {
        Encoding::Utf8 { bom: false }
    }
}

/// How [`Document::parse_bytes_with`](crate::asset_xml::Document::parse_bytes_with)
/// chooses the input encoding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EncodingPolicy {
    /// Detect BOM / UTF-16 byte pattern / XML declaration. Undeclared invalid
    /// UTF-8 falls back to Windows-1252 in tolerant mode and is an error in
    /// strict mode.
    #[default]
    Auto,
    /// Decode with exactly this encoding (a matching BOM is skipped when the
    /// encoding's `bom` flag is set; serialization reproduces the BOM flag).
    Force(Encoding),
}

/// Tolerant recovery vs. strict structural validation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ParseMode {
    /// Recover from malformed structure, record [`Diagnostic`]s and preserve
    /// the original bytes.
    #[default]
    Tolerant,
    /// Return the first structural problem as [`XmlError::Syntax`](crate::asset_xml::XmlError::Syntax). Encoding
    /// fallbacks and unparsed leftovers are also hard errors. Anno's `</>` is
    /// accepted as a normal closing tag in both modes.
    Strict,
}

/// Hard limits applied while parsing untrusted XML.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParseLimits {
    /// Maximum element nesting depth (a top-level element has depth 1).
    pub max_depth: usize,
    /// Maximum number of DOM nodes, including the document node.
    pub max_nodes: usize,
    /// Maximum number of attributes on one element.
    pub max_attributes: usize,
}

impl Default for ParseLimits {
    fn default() -> Self {
        Self {
            max_depth: 1024,
            // The current retail Anno 1800 `assets.xml` is a 289 MB document
            // with roughly 10.3 million DOM nodes, so the safe default must
            // cover legitimate game data while still bounding hostile input.
            max_nodes: 16_000_000,
            max_attributes: 4096,
        }
    }
}

/// Options for parsing.
#[derive(Debug, Clone, Default)]
pub struct ParseOptions {
    pub mode: ParseMode,
    pub encoding: EncodingPolicy,
    pub limits: ParseLimits,
}

impl ParseOptions {
    /// Tolerant mode, automatic encoding detection, default limits.
    pub fn tolerant() -> Self {
        Self::default()
    }

    /// Strict structural validation, automatic encoding detection, default limits.
    pub fn strict() -> Self {
        Self {
            mode: ParseMode::Strict,
            ..Self::default()
        }
    }

    pub fn with_mode(mut self, mode: ParseMode) -> Self {
        self.mode = mode;
        self
    }

    pub fn with_encoding(mut self, encoding: EncodingPolicy) -> Self {
        self.encoding = encoding;
        self
    }

    pub fn with_limits(mut self, limits: ParseLimits) -> Self {
        self.limits = limits;
        self
    }
}

/// Classification of a non-fatal [`Diagnostic`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DiagnosticKind {
    /// Undeclared legacy encoding / malformed UTF-8 was decoded as Windows-1252
    /// (or UTF-16 surrogates were replaced lossily).
    EncodingFallback,
    /// The XML declaration was not the first thing in the document, or occurs
    /// more than once.
    MisplacedDeclaration,
    /// A start tag, end tag or other markup could not be interpreted.
    MalformedMarkup,
    /// A comment contains `--` or ends with `-` (not well-formed XML).
    MalformedComment,
    /// A processing instruction has an invalid target.
    MalformedProcessingInstruction,
    /// A name is not a valid XML name.
    InvalidName,
    /// An attribute is malformed, duplicated or has an undecodable value.
    InvalidAttribute,
    /// An `&...;` reference is not one of the predefined entities or a valid
    /// numeric character reference. It is left verbatim and never expanded.
    UnknownEntity,
    /// More than one top-level element (a fragment).
    MultipleRootElements,
    /// Non-whitespace character data or CDATA outside the root element.
    TextOutsideRoot,
    /// An end tag has no matching start tag at all (preserved as a
    /// [`NodeKind::StrayEndTag`](crate::asset_xml::NodeKind::StrayEndTag) node).
    StrayEndTag,
    /// An end tag did not match the innermost open element; intermediate
    /// elements were closed implicitly.
    MismatchedEndTag,
    /// An element was not closed before a mismatched end tag, EOF or the end of
    /// a recovered region. It is serialized without a closing tag.
    UnclosedElement,
    /// The tokenizer could not continue; the remaining bytes were preserved as
    /// a [`NodeKind::RawMarkup`](crate::asset_xml::NodeKind::RawMarkup) node.
    UnparsedRemainder,
    /// The document contains no top-level element (empty file, plain text or
    /// only comments/declarations).
    MissingRootElement,
}

/// A non-fatal parse diagnostic. Offsets are byte offsets into the decoded
/// source text (UTF-8 for Rust strings), not into the original byte stream when
/// the input was UTF-16.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    kind: DiagnosticKind,
    offset: usize,
    message: String,
}

impl Diagnostic {
    pub(super) fn new(kind: DiagnosticKind, offset: usize, message: impl Into<String>) -> Self {
        Self {
            kind,
            offset,
            message: message.into(),
        }
    }

    pub fn kind(&self) -> DiagnosticKind {
        self.kind
    }

    /// Byte offset into the decoded source text. For a multi-byte encoding the
    /// caller can use the decoded text returned by [`Document::source`](crate::asset_xml::Document::source) to map
    /// it to a line/column.
    pub fn offset(&self) -> usize {
        self.offset
    }

    pub fn message(&self) -> &str {
        &self.message
    }

    /// Convenience 1-based line/column for the given decoded source text.
    pub fn line_column(&self, source: &str) -> (usize, usize) {
        let offset = self.offset.min(source.len());
        let mut line = 1usize;
        let mut column = 1usize;
        for ch in source[..offset].chars() {
            if ch == '\n' {
                line += 1;
                column = 1;
            } else {
                column += 1;
            }
        }
        (line, column)
    }
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} at byte {}: {}",
            diagnostic_label(self.kind),
            self.offset,
            self.message
        )
    }
}

fn diagnostic_label(kind: DiagnosticKind) -> &'static str {
    match kind {
        DiagnosticKind::EncodingFallback => "encoding fallback",
        DiagnosticKind::MisplacedDeclaration => "misplaced declaration",
        DiagnosticKind::MalformedMarkup => "malformed markup",
        DiagnosticKind::MalformedComment => "malformed comment",
        DiagnosticKind::MalformedProcessingInstruction => "malformed processing instruction",
        DiagnosticKind::InvalidName => "invalid name",
        DiagnosticKind::InvalidAttribute => "invalid attribute",
        DiagnosticKind::UnknownEntity => "unknown entity",
        DiagnosticKind::MultipleRootElements => "multiple root elements",
        DiagnosticKind::TextOutsideRoot => "text outside root",
        DiagnosticKind::StrayEndTag => "stray end tag",
        DiagnosticKind::MismatchedEndTag => "mismatched end tag",
        DiagnosticKind::UnclosedElement => "unclosed element",
        DiagnosticKind::UnparsedRemainder => "unparsed remainder",
        DiagnosticKind::MissingRootElement => "missing root element",
    }
}
