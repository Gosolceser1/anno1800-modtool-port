//! Small lexical helpers shared by the parser, reader, editor and serializer:
//! snippets, XML name validation and tolerant entity decoding.

use std::borrow::Cow;

use quick_xml::escape::unescape as xml_unescape;

pub(super) fn snippet(text: &str) -> String {
    const LIMIT: usize = 40;
    let mut out: String = text.chars().take(LIMIT).collect();
    if text.chars().count() > LIMIT {
        out.push('…');
    }
    out
}

pub(super) fn is_valid_xml_name(name: &str) -> bool {
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    let first_ok =
        first == '_' || first == ':' || first.is_ascii_alphabetic() || (first as u32) >= 0x80;
    if !first_ok {
        return false;
    }
    chars.all(|ch| {
        ch == '_'
            || ch == ':'
            || ch == '-'
            || ch == '.'
            || ch.is_ascii_alphanumeric()
            || (ch as u32) >= 0x80
    })
}

/// Tolerant check for names recovered from malformed input: non-empty and free
/// of whitespace, control characters and markup delimiters.
pub(super) fn is_plausible_name(name: &str) -> bool {
    !name.is_empty()
        && !name.chars().any(|ch| {
            ch.is_whitespace()
                || ch.is_control()
                || matches!(ch, '<' | '>' | '/' | '=' | '"' | '\'')
        })
}

/// Decode predefined entities and numeric character references. Unknown
/// references are left verbatim (never expanded or resolved).
pub(super) fn decode_entities(raw: &str) -> Cow<'_, str> {
    if !raw.contains('&') {
        return Cow::Borrowed(raw);
    }
    match xml_unescape(raw) {
        Ok(decoded) => decoded,
        Err(_) => Cow::Owned(decode_entities_tolerant(raw)),
    }
}

fn decode_entities_tolerant(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut cursor = 0;
    while cursor < raw.len() {
        let rest = &raw[cursor..];
        let Some(_) = rest.strip_prefix('&') else {
            let ch = rest.chars().next().expect("cursor is on a char boundary");
            out.push(ch);
            cursor += ch.len_utf8();
            continue;
        };
        let decoded = rest.find(';').and_then(|semicolon| {
            let body = &rest[1..semicolon];
            let value = match body {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                _ if body.starts_with("#x") || body.starts_with("#X") => {
                    u32::from_str_radix(&body[2..], 16)
                        .ok()
                        .and_then(char::from_u32)
                }
                _ if body.starts_with('#') => {
                    body[1..].parse::<u32>().ok().and_then(char::from_u32)
                }
                _ => None,
            };
            value.map(|value| (value, semicolon))
        });
        if let Some((ch, semicolon)) = decoded {
            out.push(ch);
            cursor += 1 + semicolon;
        } else {
            out.push('&');
            cursor += 1;
        }
    }
    out
}

/// Locate the first entity reference that is not predefined and not a valid
/// numeric character reference. Returns its byte offset within `raw` and a
/// snippet of the offending reference.
pub(super) fn first_bad_entity(raw: &str) -> Option<(usize, String)> {
    let bytes = raw.as_bytes();
    let mut cursor = 0;
    while cursor < bytes.len() {
        if bytes[cursor] != b'&' {
            cursor += 1;
            continue;
        }
        let rest = &raw[cursor..];
        if ["&amp;", "&lt;", "&gt;", "&quot;", "&apos;"]
            .iter()
            .any(|known| rest.starts_with(known))
        {
            cursor += 1;
            continue;
        }
        let Some(semicolon) = rest.find(';') else {
            return Some((cursor, snippet(rest)));
        };
        let body = &rest[1..semicolon];
        let valid_numeric =
            if let Some(hex) = body.strip_prefix("#x").or_else(|| body.strip_prefix("#X")) {
                !hex.is_empty()
                    && hex.bytes().all(|byte| byte.is_ascii_hexdigit())
                    && u32::from_str_radix(hex, 16)
                        .ok()
                        .and_then(char::from_u32)
                        .is_some()
            } else if let Some(decimal) = body.strip_prefix('#') {
                !decimal.is_empty()
                    && decimal.bytes().all(|byte| byte.is_ascii_digit())
                    && decimal
                        .parse::<u32>()
                        .ok()
                        .and_then(char::from_u32)
                        .is_some()
            } else {
                false
            };
        if valid_numeric {
            cursor += 1;
            continue;
        }
        let reference: String = rest[..=semicolon].chars().take(32).collect();
        return Some((cursor, reference));
    }
    None
}
