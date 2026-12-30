//! Typed FileDB interpreter (read/interpret direction).
//!
//! This ports the value conversions from FileDBReader's interpreter XML files:
//! a small XPath subset, scalar/list/Cdata encodings, enum names, string
//! encodings and a default type for values not explicitly listed.
//!
//! It also ports `InternalCompression` rules (`/Converts/InternalCompression/
//! Element`): on `interpret`, matching hex values are parsed as nested FileDB
//! documents and expanded into a nested `<Content>` element tree so ordinary
//! conversion rules can reach the inner fields; on `export` those trees are
//! serialized back to raw FileDB bytes (using the rule's `CompressionVersion`)
//! and a preceding `ByteCount` sibling is updated with the serialized length.
//!
//! Behavioural notes (from the recovered FileDBReader 5.5 implementation):
//! - The nested FileDB version is auto-detected when interpreting; the rule's
//!   `CompressionVersion` (default 1) is only used when exporting.
//! - `ReplaceTagNames` maps `Original` -> `Replacement` inside the nested
//!   tree and back again on export, for both tag and attribute names.
//! - A nested node whose corrected name is not a valid XML element name is
//!   dropped together with its subtree, mirroring `XmlDocument.CreateElement`.
//! - Export requires a direct `./Content` child of the matching node and
//!   returns an error for a missing child or malformed nested XML rather than
//!   panicking.
//! - A preceding sibling named `ByteCount` (the recovered
//!   `./preceding-sibling::ByteCount` expression; in bundled data it is
//!   immediately before `Data`) is rewritten as the little-endian Int32 hex of
//!   the serialized nested FileDB length.
//! - Malformed rule definitions (missing `Path`, non-numeric
//!   `CompressionVersion`, incomplete or duplicate `ReplaceTagNames` entries)
//!   are rejected at parse time; the recovered implementation logs and drops
//!   faulty rules instead.
//! - The old bundled writer's FileDB v3 magic bug is deliberately not
//!   reproduced: nested v3 blobs use this crate's corrected v3 writer.
//!
//! ## Per-node conversion tolerance
//!
//! Recovered from the bundled FileDBReader (`XmlInterpreter.ConvertNodeSet`,
//! `BytesizeCheck`, `XmlExporter.ConvertNodeSet`, `ConverterFunctions`):
//! - Every node selected by an explicit `Convert` rule or by the `<Default>`
//!   pass is converted independently inside a `try/catch`. A failure leaves
//!   that node's text exactly as it was (normally the original raw hex) and
//!   processing continues: later rules and the `<Default>` pass still run on
//!   the rest of the document, and children of a failed container node are
//!   still processed.
//! - Exclusion from the `<Default>` pass is computed from the rule paths (the
//!   original's `FilterOut` over `GetCombinedXPath`), not from whether a
//!   conversion succeeded. A node whose explicit conversion failed is
//!   therefore *not* retried with the default type.
//! - A non-string scalar whose byte length does not match `Marshal.SizeOf`
//!   (for `Boolean`, anything other than one byte) is rejected by
//!   `BytesizeCheck` before conversion with a "Wrong Bytesize" log and left
//!   untouched. `<Default>` uses the same check.
//! - An `<Enum>` rule with no entry for the decoded value also leaves the
//!   node untouched (`RuntimeEnum.GetValue` throws and is caught per node).
//! - Export behaves the same per node: an interpreted value that cannot be
//!   parsed as the target type is logged and left unchanged, so raw-hex
//!   fallbacks normally survive an export.
//! - Structural failures are *not* tolerated, matching the original: malformed
//!   interpreter XML, unsupported XPath, malformed/missing nested
//!   `InternalCompression` payloads on interpret and a missing nested
//!   `./Content` child on export all still return [`InterpreterError`] because
//!   the original lets those exceptions escape. Internal compression expansion
//!   and compression themselves have no per-node catch.
//! - [`Interpreter::interpret_with_report`] and
//!   [`Interpreter::export_with_report`] expose the fallbacks
//!   ([`ConversionReport`]); [`Interpreter::interpret`] and
//!   [`Interpreter::export`] keep their signatures and discard the report.
//!
//! Fallback handling and deliberate deviations from the recovered code:
//! - A fallback node is rendered with the reversible extension attribute
//!   `modtool-unconverted="true"` (parallel to `modtool-empty-attribute`).
//!   Export skips conversion for marked nodes: a leaf's raw hex is written back
//!   unchanged and a failed container keeps its children. This is needed
//!   because the original exporter has no provenance: it blindly re-parses
//!   fallback hex as the target type (e.g. `0000000000000000` left by
//!   `<Default Type="Int32">` parses as decimal 0 and shrinks from 8 bytes to
//!   4), and it re-interprets a failed container from its children's converted
//!   text. Unmarked interpreted XML (for example generated by the original
//!   tool) still follows the original export path.
//! - A list payload whose byte length is not a multiple of the element size is
//!   treated as a conversion failure (raw hex kept). The original `toSpan<T>`
//!   silently floors the count and drops the trailing bytes. No bundled
//!   interpreter/blob exercises that path.
//! - Boolean lists are decoded normally. The original uses
//!   `Marshal.SizeOf<bool>()` (4 bytes) for chunking but requires one byte per
//!   element, so every element silently becomes `False`. Double and String
//!   lists are rejected like the original (`ListFunctionsInterpret` has no
//!   entries for them). No bundled interpreter uses Boolean, Double or String
//!   lists.
//! - Invalid UTF-8/UTF-16 string payloads fall back to raw hex instead of
//!   .NET's replacement-character decoding, and invalid hex pairs are not
//!   zero-filled. Raw FileDB attribute values are always valid, even-length
//!   hex, so bundled data never takes these paths.
//! - On export, an unknown enum *name* is treated like any other per-node
//!   conversion failure. The original calls `RuntimeEnum.GetKey` outside its
//!   `try`, so that particular exception escapes and aborts the whole export.
//!   No bundled interpreter declares an `<Enum>`.
//!
//! ## Module layout
//!
//! The implementation is split by responsibility across private submodules:
//! - `rules`: interpreter XML parsing, the supported XPath subset and
//!   [`InternalCompressionRule`] definitions.
//! - `convert`: scalar/list/Cdata/enum/string conversions, the `<Default>`
//!   type and bytesize checks.
//! - `internal`: nested FileDB internal-compression expansion/export,
//!   `ByteCount` maintenance and tag renames.
//! - `xml`: interpreted XML rendering/parsing and the in-memory value tree,
//!   including the reversible fallback marker.
//! - `report`: [`ConversionReport`] and fallback/failure diagnostics.
//! - this module: public API, re-exports and pipeline orchestration.

mod convert;
mod internal;
mod report;
mod rules;
mod xml;

use std::collections::HashSet;

use thiserror::Error;

use crate::filedb::FileDbDocument;

use convert::{Structure, TextEncoding, ValueType, export_value, hex_upper, interpret_value};
use report::PendingFallback;
use rules::ConvertRule;
use xml::ValueTree;

pub use report::{ConversionFailure, ConversionFallback, ConversionReport, FallbackRule};
pub use rules::InternalCompressionRule;

#[derive(Debug, Error)]
pub enum InterpreterError {
    #[error("invalid interpreter XML: {0}")]
    Xml(String),
    #[error("interpreter feature not supported yet: {0}")]
    Unsupported(String),
    #[error("unsupported FileDB interpreter type {0:?}")]
    UnsupportedType(String),
    #[error("unsupported XPath {path:?}: {reason}")]
    BadXPath { path: String, reason: String },
    #[error("conversion failed at {path}: {reason}")]
    Conversion { path: String, reason: String },
}

/// Result of [`Interpreter::interpret_with_report`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InterpretOutput {
    /// Interpreted XML document with a `<Content>` root.
    pub xml: String,
    /// Per-node conversion fallbacks.
    pub report: ConversionReport,
}

/// Result of [`Interpreter::export_with_report`].
#[derive(Debug, Clone)]
pub struct ExportOutput {
    /// Raw FileDB document.
    pub document: FileDbDocument,
    /// Per-node conversion fallbacks and preserved unconverted nodes.
    pub report: ConversionReport,
}

#[derive(Debug, Clone)]
pub struct Interpreter {
    default: Option<ValueType>,
    rules: Vec<ConvertRule>,
    internal_compressions: Vec<InternalCompressionRule>,
}

impl Interpreter {
    /// Interpret a FileDB document into the FileDBReader typed XML form.
    ///
    /// Unlike the original CLI, nodes whose conversion fails are left in their
    /// original form (normally raw hex) and marked with
    /// `modtool-unconverted="true"` instead of aborting the document; the rest
    /// of the document still interprets. Use [`Self::interpret_with_report`]
    /// to inspect fallbacks.
    /// Structural errors (malformed rules, unsupported XPath, malformed nested
    /// `InternalCompression` payloads) still return [`InterpreterError`].
    pub fn interpret(&self, document: &FileDbDocument) -> Result<String, InterpreterError> {
        Ok(self.interpret_with_report(document)?.xml)
    }

    /// Interpret a FileDB document and report every node that could not be
    /// converted and was left untouched (matching FileDBReader's per-node
    /// tolerance).
    pub fn interpret_with_report(
        &self,
        document: &FileDbDocument,
    ) -> Result<InterpretOutput, InterpreterError> {
        let mut tree = ValueTree::from_document(document);
        for rule in &self.internal_compressions {
            tree.expand_internal_compression(rule)?;
        }
        let mut pending = Vec::new();
        for rule in &self.rules {
            let selected = tree.select(&rule.path)?;
            for id in selected {
                // FileDBReader converts `match.InnerText`; for a leaf that is
                // its text, for a container it is the concatenated descendant
                // text. On success the original sets `InnerText`, replacing
                // any children; on failure the subtree is untouched.
                let text = tree.inner_text(id);
                if text.is_empty() {
                    continue;
                }
                match interpret_value(
                    &text,
                    rule.value_type,
                    rule.structure,
                    rule.encoding,
                    &rule.enum_entries,
                ) {
                    Ok(interpreted) => {
                        let node = &mut tree.nodes[id];
                        node.value = Some(interpreted);
                        node.children.clear();
                        node.unconverted = false;
                    }
                    Err(failure) => {
                        // Mark the node (leaf or container) so export leaves
                        // it untouched instead of re-parsing raw hex or
                        // rebuilding a failed container from its children.
                        tree.nodes[id].unconverted = true;
                        pending.push(PendingFallback {
                            node_id: id,
                            rule: FallbackRule::Convert(rule.path.clone()),
                            target_type: rule.value_type.name(),
                            value: text,
                            failure,
                        });
                    }
                }
            }
        }
        if let Some(default) = self.default {
            // FileDBReader's default pass excludes every node selected by an
            // explicit Convert or InternalCompression path (`FilterOut` over
            // the combined XPath), regardless of whether conversion succeeded.
            // Otherwise a failed explicit conversion could be retried as a
            // different type.
            let mut excluded = HashSet::new();
            for rule in &self.rules {
                for id in tree.select(&rule.path)? {
                    excluded.insert(id);
                }
            }
            for rule in &self.internal_compressions {
                for id in tree.select(&rule.path)? {
                    excluded.insert(id);
                }
            }
            for id in tree.document_order() {
                if excluded.contains(&id) {
                    continue;
                }
                let Some(raw_hex) = tree.nodes[id].value.clone() else {
                    continue;
                };
                if raw_hex.is_empty() {
                    continue;
                }
                match interpret_value(
                    &raw_hex,
                    default,
                    Structure::Default,
                    TextEncoding::Utf16Le,
                    &[],
                ) {
                    Ok(interpreted) => {
                        let node = &mut tree.nodes[id];
                        node.value = Some(interpreted);
                        node.children.clear();
                        node.unconverted = false;
                    }
                    Err(failure) => {
                        tree.nodes[id].unconverted = true;
                        pending.push(PendingFallback {
                            node_id: id,
                            rule: FallbackRule::Default,
                            target_type: default.name(),
                            value: raw_hex,
                            failure,
                        });
                    }
                }
            }
        }
        let report = tree.finish_report(pending, &[]);
        Ok(InterpretOutput {
            xml: tree.render(),
            report,
        })
    }

    /// Apply the same rules in reverse: interpreted XML → raw hex FileDB v1.
    /// A CLI or caller can reserialize the returned document to v2/v3 with
    /// `FileDbDocument::with_version` and `to_bytes`.
    ///
    /// Nodes marked `modtool-unconverted="true"` by [`Self::interpret`] are
    /// preserved untouched instead of being re-parsed/rebuilt as the target
    /// type. Unmarked values follow FileDBReader's per-node tolerance: a value
    /// that does not parse as the target type is reported in the diagnostics
    /// (or, for the plain API, silently) left unchanged. Structural errors
    /// still return [`InterpreterError`].
    pub fn export(&self, interpreted_xml: &str) -> Result<FileDbDocument, InterpreterError> {
        Ok(self.export_with_report(interpreted_xml)?.document)
    }

    /// Export interpreted XML and report every node conversion that failed and
    /// every marked fallback node that was preserved untouched.
    pub fn export_with_report(
        &self,
        interpreted_xml: &str,
    ) -> Result<ExportOutput, InterpreterError> {
        let mut tree = ValueTree::parse(interpreted_xml)?;
        // Fallback nodes written by `interpret` carry `modtool-unconverted`.
        // Leave them alone: the original exporter has no provenance and would
        // blindly re-parse raw hex as a decimal/float/bool value or rebuild a
        // failed container from its children's converted text.
        let preserved: Vec<usize> = tree
            .document_order()
            .into_iter()
            .filter(|&id| tree.nodes[id].unconverted)
            .collect();
        let mut pending = Vec::new();
        for rule in &self.rules {
            let selected = tree.select(&rule.path)?;
            for id in selected {
                if tree.nodes[id].unconverted {
                    continue;
                }
                let text = tree.inner_text(id);
                if text.is_empty() {
                    continue;
                }
                match export_value(
                    &text,
                    rule.value_type,
                    rule.structure,
                    rule.encoding,
                    &rule.enum_entries,
                ) {
                    Ok(Some(bytes)) => {
                        let node = &mut tree.nodes[id];
                        node.value = Some(hex_upper(&bytes));
                        node.children.clear();
                        node.unconverted = false;
                    }
                    Ok(None) => {}
                    Err(failure) => pending.push(PendingFallback {
                        node_id: id,
                        rule: FallbackRule::Convert(rule.path.clone()),
                        target_type: rule.value_type.name(),
                        value: text,
                        failure,
                    }),
                }
            }
        }
        if let Some(default) = self.default {
            let mut excluded = HashSet::new();
            for rule in &self.rules {
                for id in tree.select(&rule.path)? {
                    excluded.insert(id);
                }
            }
            for rule in &self.internal_compressions {
                for id in tree.select(&rule.path)? {
                    excluded.insert(id);
                }
            }
            for id in tree.document_order() {
                if excluded.contains(&id) || tree.nodes[id].unconverted {
                    continue;
                }
                let Some(text) = tree.nodes[id].value.clone() else {
                    continue;
                };
                if text.is_empty() {
                    continue;
                }
                match export_value(
                    &text,
                    default,
                    Structure::Default,
                    TextEncoding::Utf16Le,
                    &[],
                ) {
                    Ok(Some(bytes)) => {
                        let node = &mut tree.nodes[id];
                        node.value = Some(hex_upper(&bytes));
                        node.children.clear();
                        node.unconverted = false;
                    }
                    Ok(None) => {}
                    Err(failure) => pending.push(PendingFallback {
                        node_id: id,
                        rule: FallbackRule::Default,
                        target_type: default.name(),
                        value: text,
                        failure,
                    }),
                }
            }
        }
        // Resolve fallback paths before internal compression detaches nested
        // subtrees from their original parents.
        let report = tree.finish_report(pending, &preserved);
        // Internal compression runs last: nested XML has already been turned
        // back into hex by the Convert/default passes above.
        for rule in &self.internal_compressions {
            tree.compress_internal_compression(rule)?;
        }
        let document = FileDbDocument::from_hex_xml(&tree.render())
            .map_err(|error| InterpreterError::Xml(error.to_string()))?;
        Ok(ExportOutput { document, report })
    }
}
