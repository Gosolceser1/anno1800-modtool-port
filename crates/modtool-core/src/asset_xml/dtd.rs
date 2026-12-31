//! DTD / entity declaration pre-scan.
//!
//! Refuses dangerous declarations in markup position before the tokenizer
//! can interpret them, while skipping comments, CDATA, PIs and quoted
//! attribute values where the marker is ordinary data.

/// Locate a DTD / entity declaration in markup position.
///
/// Comments, CDATA sections, processing instructions and quoted attribute
/// values are skipped because their content is ordinary data. A marker inside
/// malformed tag syntax (e.g. `<a><b <!DOCTYPE x>`) is still reported, because
/// it must never reach the tokenizer as an interpretable declaration.
pub(super) fn find_forbidden_dtd(source: &str) -> Option<usize> {
    let bytes = source.as_bytes();
    // Most files have no such markup, and looking for it is much faster.
    memchr::memmem::find(bytes, b"<!")?;
    let len = bytes.len();
    let mut index = 0;
    while index < len {
        if bytes[index] != b'<' {
            index += 1;
            continue;
        }
        let rest = &source[index..];
        // An unclosed comment / CDATA section / PI is malformed, not a DTD;
        // leave it to the parser's recovery.
        if let Some(body) = rest.strip_prefix("<!--") {
            let end = body.find("-->")?;
            index += 4 + end + 3;
            continue;
        }
        if let Some(body) = rest.strip_prefix("<![CDATA[") {
            let end = body.find("]]>")?;
            index += 9 + end + 3;
            continue;
        }
        if let Some(body) = rest.strip_prefix("<?") {
            let end = body.find("?>")?;
            index += 2 + end + 2;
            continue;
        }
        if let Some(offset) = dtd_marker_at(source, index) {
            return Some(offset);
        }
        // Scan the tag, skipping quoted attribute values, until `>` or an
        // unexpected `<`. A `<!DOCTYPE`-style marker outside quotes is refused.
        let mut cursor = index + 1;
        let mut quote: Option<u8> = None;
        while cursor < len {
            let byte = bytes[cursor];
            if let Some(quote_byte) = quote {
                if byte == quote_byte {
                    quote = None;
                }
                cursor += 1;
                continue;
            }
            match byte {
                b'"' | b'\'' => {
                    quote = Some(byte);
                    cursor += 1;
                }
                b'>' => {
                    cursor += 1;
                    break;
                }
                b'<' => {
                    if let Some(offset) = dtd_marker_at(source, cursor) {
                        return Some(offset);
                    }
                    break;
                }
                _ => cursor += 1,
            }
        }
        index = if cursor > index { cursor } else { index + 1 };
    }
    None
}

fn dtd_marker_at(source: &str, index: usize) -> Option<usize> {
    const MARKERS: [&str; 5] = ["doctype", "entity", "element", "attlist", "notation"];
    let rest = source.get(index..)?;
    if !rest.starts_with("<!") {
        return None;
    }
    let after = &rest[2..];
    for marker in MARKERS {
        if after.len() >= marker.len()
            && after.as_bytes()[..marker.len()].eq_ignore_ascii_case(marker.as_bytes())
        {
            return Some(index);
        }
    }
    None
}
