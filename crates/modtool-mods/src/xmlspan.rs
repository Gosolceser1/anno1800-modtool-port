//! Minimal quote/comment/CDATA-aware tag scanner.
//!
//! `modtool-core`'s DOM deliberately does not expose raw source offsets, but
//! the PACKMOD and edited-asset helpers need the exact source spelling of the
//! `<ModOps>` body and of individual operations. This scanner only runs on
//! documents that the core parser has already accepted (or produced through
//! its lossless serializer), so it can stay small: it recognises comments,
//! CDATA, processing instructions, start/end tags, quoted attribute values and
//! Anno's `</>` empty-element close, and otherwise trusts the input.
//!
//! Anything that does not look well-formed is reported as an error; callers
//! never slice through a bogus range.

/// A scanned element with byte offsets into the scanned text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ElementSpan {
    pub(crate) name: String,
    /// Start of the opening `<`.
    pub(crate) start: usize,
    /// One past the closing `>` of the element (or of its self-closing tag).
    pub(crate) end: usize,
    /// First byte of the element's content (after the opening tag).
    pub(crate) content_start: usize,
    /// Start of the element's closing tag (equals `content_start` for
    /// self-closing elements).
    pub(crate) content_end: usize,
    /// Index into the returned span list of the containing element.
    pub(crate) parent: Option<usize>,
    pub(crate) self_closing: bool,
}

impl ElementSpan {
    pub(crate) fn raw<'a>(&self, text: &'a str) -> &'a str {
        &text[self.start..self.end]
    }

    pub(crate) fn content<'a>(&self, text: &'a str) -> &'a str {
        &text[self.content_start..self.content_end]
    }
}

/// Scan all elements of a well-formed XML document/fragment in pre-order.
pub(crate) fn scan_elements(text: &str) -> Result<Vec<ElementSpan>, String> {
    let bytes = text.as_bytes();
    let len = bytes.len();
    let mut spans: Vec<ElementSpan> = Vec::new();
    let mut stack: Vec<usize> = Vec::new();
    let mut i = 0usize;
    while i < len {
        if bytes[i] != b'<' {
            i += 1;
            continue;
        }
        let rest = &text[i..];
        if let Some(inner) = rest.strip_prefix("<!--") {
            let Some(offset) = inner.find("-->") else {
                return Err(format!("unterminated comment at byte {i}"));
            };
            i += "<!--".len() + offset + "-->".len();
            continue;
        }
        if let Some(inner) = rest.strip_prefix("<![CDATA[") {
            let Some(offset) = inner.find("]]>") else {
                return Err(format!("unterminated CDATA section at byte {i}"));
            };
            i += "<![CDATA[".len() + offset + "]]>".len();
            continue;
        }
        if let Some(inner) = rest.strip_prefix("<?") {
            let Some(offset) = inner.find("?>") else {
                return Err(format!("unterminated processing instruction at byte {i}"));
            };
            i += "<?".len() + offset + "?>".len();
            continue;
        }
        if rest.starts_with("<!") {
            return Err(format!("unsupported declaration (DOCTYPE?) at byte {i}"));
        }
        if rest.starts_with("</") {
            let after = i + 2;
            // Anno's `</>` closes the innermost open element regardless of its
            // name.
            if bytes.get(after) == Some(&b'>') {
                let Some(index) = stack.pop() else {
                    return Err(format!("stray end tag at byte {i}"));
                };
                spans[index].content_end = i;
                spans[index].end = after + 1;
                i = after + 1;
                continue;
            }
            let name_end = scan_name_end(text, after);
            let name = &text[after..name_end];
            if name.is_empty() {
                return Err(format!("empty end tag name at byte {i}"));
            }
            let tag_end = find_tag_end(text, i)?;
            let Some(&index) = stack.last() else {
                return Err(format!("stray end tag </{name}> at byte {i}"));
            };
            if spans[index].name != name {
                return Err(format!(
                    "mismatched end tag </{name}> at byte {i}: expected </{}>",
                    spans[index].name
                ));
            }
            spans[index].content_end = i;
            spans[index].end = tag_end;
            stack.pop();
            i = tag_end;
            continue;
        }
        // Start tag.
        let name_start = i + 1;
        let name_end = scan_name_end(text, name_start);
        if name_end == name_start {
            return Err(format!("empty element name at byte {i}"));
        }
        let name = text[name_start..name_end].to_owned();
        let tag_end = find_tag_end(text, i)?;
        let inside = &text[i..tag_end];
        let self_closing = inside
            .strip_suffix('>')
            .unwrap_or(inside)
            .trim_end()
            .ends_with('/');
        let parent = stack.last().copied();
        let index = spans.len();
        spans.push(ElementSpan {
            name,
            start: i,
            end: tag_end,
            content_start: tag_end,
            content_end: tag_end,
            parent,
            self_closing,
        });
        if !self_closing {
            stack.push(index);
        }
        i = tag_end;
    }
    if let Some(&index) = stack.last() {
        return Err(format!(
            "unclosed element <{}> starting at byte {}",
            spans[index].name, spans[index].start
        ));
    }
    Ok(spans)
}

/// Byte offset just past the end of the tag's name.
fn scan_name_end(text: &str, from: usize) -> usize {
    let bytes = text.as_bytes();
    let mut i = from;
    while i < bytes.len() {
        match bytes[i] {
            b' ' | b'\t' | b'\r' | b'\n' | b'/' | b'>' => break,
            _ => i += 1,
        }
    }
    i
}

/// Byte offset just past the `>` that closes the tag starting at `start`.
fn find_tag_end(text: &str, start: usize) -> Result<usize, String> {
    let bytes = text.as_bytes();
    let mut quote: Option<u8> = None;
    let mut i = start + 1;
    while i < bytes.len() {
        let byte = bytes[i];
        match quote {
            Some(active) => {
                if byte == active {
                    quote = None;
                }
            }
            None => match byte {
                b'"' | b'\'' => quote = Some(byte),
                b'>' => return Ok(i + 1),
                _ => {}
            },
        }
        i += 1;
    }
    Err(format!("unterminated tag starting at byte {start}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scans_nested_and_self_closing_elements() {
        let xml = "<?xml version=\"1.0\"?>\n<ModOps>\n  <ModOp GUID=\"1\" Type=\"add\" Path=\"//a[b='>']\">\n    <Asset><Values /></Asset>\n  </ModOp>\n  <!-- <Fake/> -->\n  <ModOp GUID=\"2\" Type=\"remove\" Path=\"/\" />\n</ModOps>\n";
        let spans = scan_elements(xml).unwrap();
        let names: Vec<&str> = spans.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, vec!["ModOps", "ModOp", "Asset", "Values", "ModOp"]);
        assert_eq!(spans[0].parent, None);
        assert_eq!(spans[1].parent, Some(0));
        assert_eq!(spans[2].parent, Some(1));
        assert_eq!(spans[4].parent, Some(0));
        assert!(spans[3].self_closing);
        assert_eq!(spans[1].content(xml), "\n    <Asset><Values /></Asset>\n  ");
        assert_eq!(
            spans[1].raw(xml),
            "<ModOp GUID=\"1\" Type=\"add\" Path=\"//a[b='>']\">\n    <Asset><Values /></Asset>\n  </ModOp>"
        );
        assert!(spans[3].raw(xml).starts_with("<Values"));
        assert!(spans[4].raw(xml).ends_with("/>"));
        assert_eq!(
            spans[0].content(xml).len(),
            spans[0].content_end - spans[0].content_start
        );
    }

    #[test]
    fn handles_anno_empty_close_and_cdata() {
        let xml = "<Root><A></><B><![CDATA[<x>]]></B></Root>";
        let spans = scan_elements(xml).unwrap();
        assert_eq!(spans.len(), 3);
        assert_eq!(spans[1].raw(xml), "<A></>");
        assert_eq!(spans[2].raw(xml), "<B><![CDATA[<x>]]></B>");
    }

    #[test]
    fn rejects_unbalanced_markup() {
        assert!(scan_elements("<A><B></A>").is_err());
        assert!(scan_elements("<A><B></B>").is_err());
        assert!(scan_elements("<A x=\"1>").is_err());
        assert!(scan_elements("<!-- open").is_err());
    }
}
