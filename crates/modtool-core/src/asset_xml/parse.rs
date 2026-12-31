//! Parsing entry points and the tolerant / strict DOM builder.
//!
//! `quick-xml` tokenizes the decoded source; the `Parser` turns events into
//! DOM nodes, recovers from malformed structure and reports diagnostics
//! (or rejects the input in strict mode). DTD declarations are refused by
//! the pre-scan in `super::dtd` before tokenization starts.

use quick_xml::Reader;
use quick_xml::events::{BytesEnd, BytesStart, Event};

use super::config::{Diagnostic, DiagnosticKind, Encoding, ParseLimits, ParseMode, ParseOptions};
use super::dtd::find_forbidden_dtd;
use super::encoding::decode_source;
use super::error::XmlError;
use super::model::{Attribute, Document, Form, NONE, NodeKind, Span, Tree};
use super::parts::{PART, parse_in_parts};
use super::text::{first_bad_entity, is_plausible_name, is_valid_xml_name, snippet};

impl Document {
    // -- Construction -------------------------------------------------------

    /// Parse text (UTF-8, auto-encoded) in tolerant mode.
    pub fn parse(xml: &str) -> Result<Document, XmlError> {
        Self::parse_with(xml, &ParseOptions::default())
    }

    /// Parse text in strict structural mode. Anno's `</>` is still accepted.
    pub fn parse_strict(xml: &str) -> Result<Document, XmlError> {
        Self::parse_with(xml, &ParseOptions::strict())
    }

    /// Parse raw bytes in tolerant mode, auto-detecting BOM / UTF-16 / declared
    /// encoding, with a Windows-1252 fallback for undeclared invalid UTF-8.
    pub fn parse_bytes(bytes: &[u8]) -> Result<Document, XmlError> {
        Self::parse_bytes_with(bytes, &ParseOptions::default())
    }

    /// Parse raw bytes in strict structural mode (undeclared legacy encodings
    /// are an error; declared Windows-1252 / ISO-8859-1 still works).
    pub fn parse_bytes_strict(bytes: &[u8]) -> Result<Document, XmlError> {
        Self::parse_bytes_with(bytes, &ParseOptions::strict())
    }

    /// Parse text with explicit options.
    pub fn parse_with(xml: &str, options: &ParseOptions) -> Result<Document, XmlError> {
        Self::parse_bytes_with(xml.as_bytes(), options)
    }

    /// Parse raw bytes with explicit options.
    pub fn parse_bytes_with(bytes: &[u8], options: &ParseOptions) -> Result<Document, XmlError> {
        let (source, encoding, diagnostics) = decode_source(bytes, options)?;
        // Refuse DTD/entity declarations up front. This lexical pass skips
        // comments, CDATA, processing instructions and quoted attribute values
        // (where the marker is ordinary data), but also catches declarations
        // hidden inside malformed tags that the tokenizer would not report as
        // `DocType` events.
        if let Some(offset) = find_forbidden_dtd(&source) {
            return Err(XmlError::DtdForbidden { offset });
        }
        if diagnostics.is_empty()
            && let Some(tree) = parse_in_parts(&source, options, PART)
        {
            return Ok(Document {
                source,
                encoding,
                tree,
            });
        }
        Builder::new(source, encoding, diagnostics).parse(options)
    }
}

// ---------------------------------------------------------------------------
// Parsing
// ---------------------------------------------------------------------------

struct Builder {
    source: String,
    encoding: Encoding,
    tree: Tree,
}

impl Builder {
    fn new(source: String, encoding: Encoding, diagnostics: Vec<Diagnostic>) -> Self {
        let mut tree = Tree::new();
        tree.diagnostics = diagnostics;
        Self {
            source,
            encoding,
            tree,
        }
    }

    fn parse(self, options: &ParseOptions) -> Result<Document, XmlError> {
        let Builder {
            source,
            encoding,
            mut tree,
        } = self;
        {
            let mut parser = Parser::new(&source, &mut tree, options);
            parser.read(0)?;
            parser.finish()?;
        }
        Ok(Document {
            source,
            encoding,
            tree,
        })
    }
}

pub(super) struct Parser<'a> {
    source: &'a str,
    tree: &'a mut Tree,
    strict: bool,
    limits: ParseLimits,
    /// Stack of open element indices.
    stack: Vec<u32>,
    top_level_elements: usize,
    seen_declaration: bool,
    seen_non_declaration: bool,
}

impl<'a> Parser<'a> {
    pub(super) fn new(source: &'a str, tree: &'a mut Tree, options: &ParseOptions) -> Self {
        Self {
            source,
            tree,
            strict: options.mode == ParseMode::Strict,
            limits: options.limits,
            stack: Vec::new(),
            top_level_elements: 0,
            seen_declaration: false,
            seen_non_declaration: false,
        }
    }

    /// Begins inside the root element, which stands in an earlier part.
    pub(super) fn enter_root(&mut self, raw: Span, name: Span) {
        let root = (self.tree).alloc_element(name, Vec::new(), Form::Explicit, raw);
        self.tree.link_last(0, root);
        self.stack.push(root);
        self.top_level_elements = 1;
        self.seen_non_declaration = true;
    }

    pub(super) fn open_elements(&self) -> &[u32] {
        &self.stack
    }

    /// Reads the source from `start` to its end.
    pub(super) fn read(&mut self, start: usize) -> Result<(), XmlError> {
        let source = self.source;
        let mut reader = Reader::from_str(&source[start..]);
        {
            let config = reader.config_mut();
            // We recover structure ourselves so `</>`, mismatched and unclosed
            // tags can be handled and reported with precise diagnostics.
            config.check_end_names = false;
            config.allow_unmatched_ends = true;
            config.check_comments = false;
            config.trim_text(false);
            config.expand_empty_elements = false;
            config.trim_markup_names_in_closing_tags = true;
        }
        loop {
            let before = start + reader.buffer_position() as usize;
            let event = reader.read_event();
            let after = start + reader.buffer_position() as usize;
            let before = before.min(source.len());
            let after = after.min(source.len()).max(before);
            let is_declaration = matches!(&event, Ok(Event::Decl(_)));
            if !is_declaration {
                self.seen_non_declaration = true;
            }
            match event {
                Ok(Event::Eof) => break,
                Ok(Event::Start(start)) => self.handle_start(&start, before, after, false)?,
                Ok(Event::Empty(start)) => self.handle_start(&start, before, after, true)?,
                Ok(Event::End(end)) => self.handle_end(&end, before, after)?,
                Ok(Event::Text(_)) => self.handle_text(before, after)?,
                Ok(Event::CData(_)) => self.handle_cdata(before, after)?,
                Ok(Event::Comment(_)) => self.handle_comment(before, after)?,
                Ok(Event::Decl(_)) => self.handle_declaration(before, after)?,
                Ok(Event::PI(_)) => self.handle_processing_instruction(before, after)?,
                Ok(Event::DocType(_)) => return Err(XmlError::DtdForbidden { offset: before }),
                Err(error) => {
                    self.handle_read_error(error, before)?;
                    // Stop tokenizing, but still run `finish` so open elements
                    // are marked implicitly closed and the preserved remainder
                    // round-trips exactly.
                    break;
                }
            }
        }
        Ok(())
    }

    // -- Diagnostics and limits --------------------------------------------

    fn report(
        &mut self,
        offset: usize,
        kind: DiagnosticKind,
        message: impl Into<String>,
    ) -> Result<(), XmlError> {
        let message = message.into();
        if self.strict {
            Err(XmlError::Syntax { offset, message })
        } else {
            self.tree
                .diagnostics
                .push(Diagnostic::new(kind, offset, message));
            Ok(())
        }
    }

    fn ensure_node_capacity(&self, offset: usize) -> Result<(), XmlError> {
        if self.tree.nodes.len() >= self.limits.max_nodes {
            Err(XmlError::LimitExceeded {
                what: "node",
                limit: self.limits.max_nodes,
                offset,
            })
        } else {
            Ok(())
        }
    }

    fn alloc_raw_markup(&mut self, before: usize, after: usize) -> Result<(), XmlError> {
        let parent = self.stack.last().copied().unwrap_or(0);
        self.ensure_node_capacity(before)?;
        let index = self.tree.alloc(
            NodeKind::RawMarkup,
            Form::Explicit,
            Span::new(before, after),
        );
        self.tree.link_last(parent, index);
        Ok(())
    }

    // -- Event handlers -----------------------------------------------------

    fn handle_start(
        &mut self,
        start: &BytesStart<'_>,
        before: usize,
        after: usize,
        self_closing: bool,
    ) -> Result<(), XmlError> {
        let source = self.source;
        let raw = &source[before..after];
        let name_bytes = start.name();
        let name = std::str::from_utf8(name_bytes.as_ref())
            .ok()
            .filter(|name| {
                !name.is_empty()
                    && raw.starts_with('<')
                    && raw[1..].starts_with(*name)
                    && is_plausible_name(name)
            });
        let Some(name) = name else {
            self.report(
                before,
                DiagnosticKind::MalformedMarkup,
                format!("malformed start tag {}", snippet(raw)),
            )?;
            return self.alloc_raw_markup(before, after);
        };
        if !is_valid_xml_name(name) {
            self.report(
                before,
                DiagnosticKind::InvalidName,
                format!("invalid XML element name {name:?}"),
            )?;
        }

        let attrs = self.collect_attributes(start, before)?;

        if self.stack.len() + 1 > self.limits.max_depth {
            return Err(XmlError::LimitExceeded {
                what: "element depth",
                limit: self.limits.max_depth,
                offset: before,
            });
        }
        self.ensure_node_capacity(before)?;

        let parent = self.stack.last().copied().unwrap_or(0);
        if parent == 0 {
            self.top_level_elements += 1;
            if self.top_level_elements > 1 {
                self.report(
                    before,
                    DiagnosticKind::MultipleRootElements,
                    format!(
                        "multiple root elements: <{name}> is top-level element #{}",
                        self.top_level_elements
                    ),
                )?;
            }
        }

        let form = if self_closing {
            Form::SelfClosing
        } else {
            Form::Explicit
        };
        let name_span = Span::new(before + 1, before + 1 + name.len());
        let index = self
            .tree
            .alloc_element(name_span, attrs, form, Span::new(before, after));
        self.tree.link_last(parent, index);
        if !self_closing {
            self.stack.push(index);
        }
        Ok(())
    }

    fn collect_attributes(
        &mut self,
        start: &BytesStart<'_>,
        offset: usize,
    ) -> Result<Vec<Attribute>, XmlError> {
        let mut attrs: Vec<Attribute> = Vec::new();
        for item in start.attributes() {
            match item {
                Ok(attr) => {
                    let Ok(name) = std::str::from_utf8(attr.key.as_ref()) else {
                        self.report(
                            offset,
                            DiagnosticKind::InvalidAttribute,
                            "attribute name is not valid UTF-8",
                        )?;
                        continue;
                    };
                    if !is_valid_xml_name(name) {
                        self.report(
                            offset,
                            DiagnosticKind::InvalidName,
                            format!("invalid attribute name {name:?}"),
                        )?;
                        continue;
                    }
                    let Ok(raw_value) = std::str::from_utf8(attr.value.as_ref()) else {
                        self.report(
                            offset,
                            DiagnosticKind::InvalidAttribute,
                            format!("value of attribute {name:?} is not valid UTF-8"),
                        )?;
                        continue;
                    };
                    if attrs.iter().any(|existing| existing.name() == name) {
                        self.report(
                            offset,
                            DiagnosticKind::InvalidAttribute,
                            format!("duplicate attribute {name:?}"),
                        )?;
                        continue;
                    }
                    if let Some((position, bad)) = first_bad_entity(raw_value) {
                        self.report(
                            offset + position,
                            DiagnosticKind::UnknownEntity,
                            format!(
                                "unknown or malformed entity reference {bad:?} in attribute {name:?}"
                            ),
                        )?;
                    }
                    if attrs.len() >= self.limits.max_attributes {
                        return Err(XmlError::LimitExceeded {
                            what: "attributes per element",
                            limit: self.limits.max_attributes,
                            offset,
                        });
                    }
                    attrs.push(Attribute {
                        name: name.to_owned(),
                        raw_value: raw_value.to_owned(),
                    });
                }
                Err(error) => {
                    self.report(
                        offset,
                        DiagnosticKind::InvalidAttribute,
                        format!("malformed attribute: {error}"),
                    )?;
                }
            }
        }
        Ok(attrs)
    }

    fn handle_end(
        &mut self,
        end: &BytesEnd<'_>,
        before: usize,
        after: usize,
    ) -> Result<(), XmlError> {
        let source = self.source;
        let raw = &source[before..after];
        let raw_name = end.name();
        let raw_name_bytes = raw_name.as_ref();

        if raw_name_bytes.is_empty() {
            if raw == "</>" {
                // Anno 1800 empty closing tag: closes the innermost open element.
                if let Some(index) = self.stack.pop() {
                    self.tree.nodes[index as usize].form = Form::AnnoEmpty;
                } else {
                    self.report(
                        before,
                        DiagnosticKind::StrayEndTag,
                        "empty closing tag `</>` has no matching start tag",
                    )?;
                    self.alloc_stray_end_tag(before, after)?;
                }
            } else {
                self.report(
                    before,
                    DiagnosticKind::StrayEndTag,
                    format!("malformed end tag {}", snippet(raw)),
                )?;
                self.alloc_stray_end_tag(before, after)?;
            }
            return Ok(());
        }

        let name = std::str::from_utf8(raw_name_bytes).unwrap_or("").trim();
        if self.strict && !(raw.starts_with("</") && raw[2..].starts_with(name)) {
            return Err(XmlError::Syntax {
                offset: before,
                message: format!("malformed end tag {}", snippet(raw)),
            });
        }

        let match_position = {
            let stack = &self.stack;
            let tree = &self.tree;
            stack
                .iter()
                .rposition(|&index| tree.element_name(source, index) == Some(name))
        };

        match match_position {
            Some(position) if position + 1 == self.stack.len() => {
                let index = self.stack.pop().expect("matched an open element");
                self.finish_explicit_close(index, before, after);
            }
            Some(position) => {
                let top_name = self
                    .stack
                    .last()
                    .and_then(|&index| self.tree.element_name(source, index))
                    .unwrap_or("?")
                    .to_owned();
                self.report(
                    before,
                    DiagnosticKind::MismatchedEndTag,
                    format!(
                        "end tag </{name}> does not match open element <{top_name}>; closing <{top_name}> implicitly"
                    ),
                )?;
                while self.stack.len() > position + 1 {
                    let index = self.stack.pop().expect("stack longer than position");
                    let open_name = self
                        .tree
                        .element_name(source, index)
                        .unwrap_or("?")
                        .to_owned();
                    let start = self.tree.nodes[index as usize].raw.start as usize;
                    self.tree.nodes[index as usize].form = Form::Implicit;
                    self.report(
                        start,
                        DiagnosticKind::UnclosedElement,
                        format!("element <{open_name}> was not closed before </{name}>"),
                    )?;
                }
                let index = self.stack.pop().expect("matched an open element");
                self.finish_explicit_close(index, before, after);
            }
            None => {
                self.report(
                    before,
                    DiagnosticKind::StrayEndTag,
                    format!("end tag </{name}> has no matching start tag"),
                )?;
                self.alloc_stray_end_tag(before, after)?;
            }
        }
        Ok(())
    }

    fn finish_explicit_close(&mut self, index: u32, before: usize, after: usize) {
        self.tree.nodes[index as usize].form = Form::Explicit;
        let element = self.tree.nodes[index as usize].element as usize;
        if let Some(extra) = self.tree.elements.get_mut(element) {
            extra.close_raw = Span::new(before, after);
        }
    }

    fn alloc_stray_end_tag(&mut self, before: usize, after: usize) -> Result<(), XmlError> {
        let parent = self.stack.last().copied().unwrap_or(0);
        self.ensure_node_capacity(before)?;
        let index = self.tree.alloc(
            NodeKind::StrayEndTag,
            Form::Explicit,
            Span::new(before, after),
        );
        self.tree.link_last(parent, index);
        Ok(())
    }

    fn handle_text(&mut self, before: usize, after: usize) -> Result<(), XmlError> {
        let source = self.source;
        let raw = &source[before..after];
        if raw.is_empty() {
            return Ok(());
        }
        let parent = self.stack.last().copied().unwrap_or(0);
        if parent == 0 && !raw.trim().is_empty() {
            self.report(
                before,
                DiagnosticKind::TextOutsideRoot,
                format!("character data outside the root element: {}", snippet(raw)),
            )?;
        }
        if raw.contains('&')
            && let Some((position, bad)) = first_bad_entity(raw)
        {
            self.report(
                before + position,
                DiagnosticKind::UnknownEntity,
                format!("unknown or malformed entity reference {bad:?}"),
            )?;
        }

        // Merge contiguous character data into one text node (quick-xml may in
        // principle split it; this keeps the DOM tidy without changing bytes).
        let last = self.tree.nodes[parent as usize].last_child;
        if last != NONE {
            let mergeable = {
                let node = &self.tree.nodes[last as usize];
                node.kind == NodeKind::Text
                    && !self.tree.raw_overrides.contains_key(&last)
                    && node.raw.end as usize == before
            };
            if mergeable {
                self.tree.nodes[last as usize].raw.end = after as u32;
                return Ok(());
            }
        }

        self.ensure_node_capacity(before)?;
        let index = self
            .tree
            .alloc(NodeKind::Text, Form::Explicit, Span::new(before, after));
        self.tree.link_last(parent, index);
        Ok(())
    }

    fn handle_cdata(&mut self, before: usize, after: usize) -> Result<(), XmlError> {
        let content_start = (before + 9).min(after);
        let content_end = after.saturating_sub(3).max(content_start);
        let parent = self.stack.last().copied().unwrap_or(0);
        if parent == 0 {
            self.report(
                before,
                DiagnosticKind::TextOutsideRoot,
                "CDATA section outside the root element",
            )?;
        }
        self.ensure_node_capacity(before)?;
        let index = self.tree.alloc(
            NodeKind::CData,
            Form::Explicit,
            Span::new(content_start, content_end),
        );
        self.tree.link_last(parent, index);
        Ok(())
    }

    fn handle_comment(&mut self, before: usize, after: usize) -> Result<(), XmlError> {
        let source = self.source;
        let content_start = (before + 4).min(after);
        let content_end = after.saturating_sub(3).max(content_start);
        let content = &source[content_start..content_end];
        if content.contains("--") || content.ends_with('-') {
            self.report(
                before,
                DiagnosticKind::MalformedComment,
                "comment contains \"--\" or ends with '-'",
            )?;
        }
        let parent = self.stack.last().copied().unwrap_or(0);
        self.ensure_node_capacity(before)?;
        let index = self.tree.alloc(
            NodeKind::Comment,
            Form::Explicit,
            Span::new(content_start, content_end),
        );
        self.tree.link_last(parent, index);
        Ok(())
    }

    fn handle_processing_instruction(
        &mut self,
        before: usize,
        after: usize,
    ) -> Result<(), XmlError> {
        let source = self.source;
        let content_start = (before + 2).min(after);
        let content_end = after.saturating_sub(2).max(content_start);
        let content = &source[content_start..content_end];
        let target = content
            .trim_start()
            .split(|ch: char| ch.is_whitespace())
            .next()
            .unwrap_or("");
        if target.is_empty() || !is_valid_xml_name(target) || target.eq_ignore_ascii_case("xml") {
            self.report(
                before,
                DiagnosticKind::MalformedProcessingInstruction,
                format!("invalid processing instruction target {target:?}"),
            )?;
        }
        let parent = self.stack.last().copied().unwrap_or(0);
        self.ensure_node_capacity(before)?;
        let index = self.tree.alloc(
            NodeKind::ProcessingInstruction,
            Form::Explicit,
            Span::new(content_start, content_end),
        );
        self.tree.link_last(parent, index);
        Ok(())
    }

    fn handle_declaration(&mut self, before: usize, after: usize) -> Result<(), XmlError> {
        let content_start = (before + 5).min(after);
        let content_end = after.saturating_sub(2).max(content_start);
        if !self.stack.is_empty() || self.seen_non_declaration || self.seen_declaration {
            self.report(
                before,
                DiagnosticKind::MisplacedDeclaration,
                "XML declaration must appear once at the very start of the document",
            )?;
        }
        self.seen_declaration = true;
        let parent = self.stack.last().copied().unwrap_or(0);
        self.ensure_node_capacity(before)?;
        let index = self.tree.alloc(
            NodeKind::Declaration,
            Form::Explicit,
            Span::new(content_start, content_end),
        );
        self.tree.link_last(parent, index);
        Ok(())
    }

    fn handle_read_error(
        &mut self,
        error: quick_xml::Error,
        before: usize,
    ) -> Result<(), XmlError> {
        let rest = &self.source[before.min(self.source.len())..];
        // DTD/entity declarations must be refused even if they appear after a
        // malformed region that the tokenizer could not parse.
        for marker in [
            "<!DOCTYPE",
            "<!ENTITY",
            "<!ELEMENT",
            "<!ATTLIST",
            "<!NOTATION",
        ] {
            if let Some(position) = rest.find(marker) {
                return Err(XmlError::DtdForbidden {
                    offset: before + position,
                });
            }
        }
        if self.strict {
            return Err(XmlError::Syntax {
                offset: before,
                message: format!("{error}"),
            });
        }
        self.report(
            before,
            DiagnosticKind::UnparsedRemainder,
            format!("could not parse markup ({error}); remaining input preserved verbatim"),
        )?;
        let end = self.source.len();
        if before < end {
            self.alloc_raw_markup(before, end)?;
        }
        Ok(())
    }

    pub(super) fn finish(&mut self) -> Result<(), XmlError> {
        let source = self.source;
        while let Some(index) = self.stack.pop() {
            let name = self
                .tree
                .element_name(source, index)
                .unwrap_or("?")
                .to_owned();
            let start = self.tree.nodes[index as usize].raw.start as usize;
            if self.strict {
                return Err(XmlError::Syntax {
                    offset: start,
                    message: format!("unclosed element <{name}> at end of input"),
                });
            }
            self.tree.nodes[index as usize].form = Form::Implicit;
            self.tree.diagnostics.push(Diagnostic::new(
                DiagnosticKind::UnclosedElement,
                start,
                format!("element <{name}> was not closed before end of input"),
            ));
        }
        if self.top_level_elements == 0 {
            if self.strict {
                return Err(XmlError::Syntax {
                    offset: 0,
                    message: "document has no root element".to_owned(),
                });
            }
            self.tree.diagnostics.push(Diagnostic::new(
                DiagnosticKind::MissingRootElement,
                0,
                "document has no root element",
            ));
        }
        Ok(())
    }
}
