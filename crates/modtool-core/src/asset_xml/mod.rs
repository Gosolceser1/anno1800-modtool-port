//! Tolerant, lossless-enough DOM for Anno 1800 asset / template / ModOp XML.
//!
//! The game's XML is rich, partly undocumented and version-dependent. A typed
//! only parser would silently drop fields, so this module keeps a **complete
//! editable DOM** in which every node still remembers its original lexical
//! form. Unknown elements, attributes, comments, CDATA sections, processing
//! instructions and even malformed markup survive a parse → serialize cycle
//! byte-for-byte unless they are explicitly edited.
//!
//! # What is supported
//!
//! * Elements, attributes (single or double quoted), character data, comments,
//!   CDATA sections, processing instructions and XML declarations.
//! * Anno 1800's empty closing tag `</>` (the FileDBReader tool calls it the
//!   "empty closing tag"). It closes the currently open element and is written
//!   back as `</>`.
//! * Fragments and broken files: several top-level elements, unmatched start or
//!   end tags, unclosed elements at EOF, plain-text `.xml` placeholders and
//!   truncated trailing markup. In [`ParseMode::Tolerant`] these are recovered
//!   and reported through [`Document::diagnostics`]; the original bytes are
//!   still reproduced on serialization.
//! * Encodings: UTF-8 (with or without BOM), UTF-16 LE/BE (BOM or `<\0`
//!   sniffing), and the legacy Windows-1252 / ISO-8859-1 8-bit files found in
//!   the bundled data. Declared encodings are honoured; undeclared invalid
//!   UTF-8 is decoded as Windows-1252 in tolerant mode.
//! * Entity references and numeric character references are decoded on access
//!   ([`Document::text_content`], [`Attribute::value`]); the raw spelling is
//!   kept so serialization is lossless even for `&#65;` or `&apos;`.
//!
//! # Safety
//!
//! XML DTDs and entity declarations are **refused** with
//! [`XmlError::DtdForbidden`] before any of their content is interpreted:
//! `<!DOCTYPE ...>`, `<!ENTITY ...>` and the other DTD declarations are never
//! resolved, and external entities are never fetched. Only the five predefined
//! XML entities and numeric character references are decoded; anything else is
//! left verbatim (and reported as an unknown entity in tolerant mode).
//! Parsing is bounded by [`ParseLimits`] (depth, node count, attributes per
//! element) so hostile input cannot exhaust the stack or memory silently.
//!
//! This is deliberately **not** a validating parser: it does not know the Anno
//! schema, does not check element/attribute order and does not enforce XML 1.0
//! character restrictions beyond safe structure handling.
//!
//! # Lossless model
//!
//! A [`Document`] owns its decoded source text and a compact arena of nodes.
//! Parsed nodes point back into the source for their raw lexemes (start tag,
//! closing tag, escaped text, comment body, ...), so parsing the 90.9 MB retail
//! `assets.xml` does not duplicate every character. New or edited nodes keep
//! owned strings instead. Node links use 32-bit arena indices; the DOM has no
//! parent-pointer cycles, is cheap to clone and drops without recursion.
//!
//! Editing an element marks that element as *dirty*; its start and end tags are
//! then regenerated canonically (`<Name attr="value">...</Name>`). Everything
//! else in the document keeps its original bytes. Original attribute quoting
//! and whitespace inside a dirty element's own tags are normalised; untouched
//! elements are never rewritten.
//!
//! # Example
//!
//! ```
//! use modtool_core::asset_xml::{Document, ParseOptions};
//!
//! let mut doc = Document::parse(
//!     "<AssetList>\n  <Asset><Values><Standard><GUID>42</GUID></Standard></Values></Asset>\n</AssetList>",
//! )
//! .unwrap();
//! assert_eq!(doc.root_element().and_then(|r| doc.name(r)), Some("AssetList"));
//! let asset = doc.descendants_named(doc.root(), "Asset").next().unwrap();
//! let guid = doc.find_path(asset, &["Values", "Standard", "GUID"]).unwrap();
//! assert_eq!(doc.text_content(guid).as_deref(), Some("42"));
//! doc.set_text_content(guid, "43").unwrap();
//! assert!(doc.to_string().contains("<GUID>43</GUID>"));
//!
//! // Strict mode rejects what tolerant mode recovers, but Anno's `</>` is a
//! // supported extension in both modes.
//! assert!(Document::parse_strict("<Root><Value></></Root>").is_ok());
//! assert!(Document::parse_strict("<Root><Value>").is_err());
//! ```
//!
//! # Known limitations
//!
//! * The FC raw-binary `CDATA[<len><bytes>]` dialect used by world-map `.fc`
//!   files is a separate format and is not decoded here: those blocks are not
//!   interpreted as hex/binary payloads. The bytes of such files are still
//!   preserved exactly by tolerant parsing (the Windows-1252 fallback mapping
//!   is bijective), and plain-text `.fc` content (such as `trelawny.fc`, which
//!   is hex-encoded text) parses like ordinary XML.
//! * Namespaces are not resolved; `p:Element` is kept as the literal name
//!   `p:Element` and attributes are matched by their full qualified name.
//! * Encoding conversion is not exposed; serialization always uses the
//!   encoding the document was parsed from. Characters that cannot be
//!   represented in a legacy output encoding are written as numeric character
//!   references.
//! * No XPath, no schema validation, no pretty-printer (the original indentation
//!   and whitespace text nodes are preserved as-is).

//! # Module layout
//!
//! The implementation is split by responsibility inside this private module
//! directory; everything public is re-exported here so the public paths remain
//! `modtool_core::asset_xml::*`:
//!
//! * `config` — [`Encoding`], [`EncodingPolicy`], [`ParseMode`], [`ParseLimits`],
//!   [`ParseOptions`], [`DiagnosticKind`] and [`Diagnostic`].
//! * `error` — [`XmlError`].
//! * `model` — [`NodeId`], [`NodeKind`], [`Attribute`], [`DocumentStats`], the
//!   arena and the [`Document`] handle.
//! * `encoding` — BOM / UTF-16 sniffing, declared and forced decoding, and the
//!   Windows-1252 codec.
//! * `dtd` — the pre-parse DTD / entity declaration scan.
//! * `text` — name validation, snippets and entity decoding.
//! * `parse` — parsing entry points and the tolerant / strict DOM builder.
//! * `read` — introspection, navigation and attribute / text accessors.
//! * `edit` — node creation, mutation and cloning.
//! * `serialize` — text, byte and canonical tag serialization.

mod changes;
mod config;
mod dtd;
mod edit;
mod encoding;
mod error;
mod model;
mod parse;
mod parts;
mod read;
mod serialize;
mod steps;
mod text;

pub use config::{
    Diagnostic, DiagnosticKind, Encoding, EncodingPolicy, ParseLimits, ParseMode, ParseOptions,
};
pub use error::XmlError;
pub use model::{Attribute, Document, DocumentStats, NodeId, NodeKind};
pub use read::apply_source_edits;

// ---------------------------------------------------------------------------
// Module-level conveniences
// ---------------------------------------------------------------------------

/// Parse text (UTF-8) in tolerant mode. Shorthand for [`Document::parse`].
pub fn parse(xml: &str) -> Result<Document, XmlError> {
    Document::parse(xml)
}

/// Parse raw bytes in tolerant mode, auto-detecting the encoding. Shorthand for
/// [`Document::parse_bytes`].
pub fn parse_bytes(bytes: &[u8]) -> Result<Document, XmlError> {
    Document::parse_bytes(bytes)
}
