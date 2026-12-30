//! The text of a predicate: keywords, comparisons and functions.

use super::*;

pub(super) fn strip_outer_parens(expr: &str) -> Option<&str> {
    let expr = expr.trim();
    if !expr.starts_with('(') || !expr.ends_with(')') {
        return None;
    }
    let mut depth = 0usize;
    let mut quote: Option<char> = None;
    for (index, character) in expr.char_indices() {
        if let Some(active) = quote {
            if character == active {
                quote = None;
            }
            continue;
        }
        match character {
            '\'' | '"' => quote = Some(character),
            '(' => depth += 1,
            ')' => {
                depth = depth.saturating_sub(1);
                if depth == 0 && index + 1 != expr.len() {
                    return None;
                }
            }
            _ => {}
        }
    }
    Some(&expr[1..expr.len() - 1])
}

/// Split `expr` at top-level occurrences of a boolean keyword (`and`/`or`).
#[allow(clippy::collapsible_match)]
pub(super) fn split_keyword<'a>(expr: &'a str, keyword: &str) -> Option<Vec<&'a str>> {
    let bytes = expr.as_bytes();
    let keyword_bytes = keyword.as_bytes();
    let mut parts = Vec::new();
    let mut start = 0usize;
    let mut quotes: Option<u8> = None;
    let mut brackets = 0usize;
    let mut parens = 0usize;
    let mut index = 0usize;
    while index < bytes.len() {
        let byte = bytes[index];
        if let Some(active) = quotes {
            if byte == active {
                quotes = None;
            }
            index += 1;
            continue;
        }
        match byte {
            b'\'' | b'"' => quotes = Some(byte),
            b'[' => brackets += 1,
            b']' => brackets = brackets.saturating_sub(1),
            b'(' => parens += 1,
            b')' => parens = parens.saturating_sub(1),
            _ if brackets == 0 && parens == 0 => {
                if index + keyword_bytes.len() <= bytes.len()
                    && &bytes[index..index + keyword_bytes.len()] == keyword_bytes
                {
                    let before_ok = index == 0 || !is_name_byte(bytes[index - 1]);
                    let after = index + keyword_bytes.len();
                    let after_ok = after == bytes.len() || !is_name_byte(bytes[after]);
                    if before_ok && after_ok {
                        parts.push(expr[start..index].trim());
                        start = after;
                        index = after;
                        continue;
                    }
                }
            }
            _ => {}
        }
        index += 1;
    }
    if parts.is_empty() {
        None
    } else {
        parts.push(expr[start..].trim());
        Some(parts)
    }
}

fn is_name_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.')
}

pub(super) fn split_comparison(expr: &str) -> Option<(&str, &str, &str)> {
    let bytes = expr.as_bytes();
    let mut quotes: Option<u8> = None;
    let mut brackets = 0usize;
    let mut parens = 0usize;
    let mut index = 0usize;
    while index < bytes.len() {
        let byte = bytes[index];
        if let Some(active) = quotes {
            if byte == active {
                quotes = None;
            }
            index += 1;
            continue;
        }
        match byte {
            b'\'' | b'"' => {
                quotes = Some(byte);
                index += 1;
            }
            b'[' => {
                brackets += 1;
                index += 1;
            }
            b']' => {
                brackets = brackets.saturating_sub(1);
                index += 1;
            }
            b'(' => {
                parens += 1;
                index += 1;
            }
            b')' => {
                parens = parens.saturating_sub(1);
                index += 1;
            }
            _ if brackets == 0 && parens == 0 => {
                let (operator, length) = if bytes[index..].starts_with(b"!=") {
                    ("!=", 2)
                } else if bytes[index..].starts_with(b"<=") {
                    ("<=", 2)
                } else if bytes[index..].starts_with(b">=") {
                    (">=", 2)
                } else if byte == b'=' {
                    ("=", 1)
                } else if byte == b'<' {
                    ("<", 1)
                } else if byte == b'>' {
                    (">", 1)
                } else {
                    index += 1;
                    continue;
                };
                let lhs = expr[..index].trim();
                let rhs = expr[index + length..].trim();
                if lhs.is_empty() || rhs.is_empty() {
                    return None;
                }
                return Some((lhs, operator, rhs));
            }
            _ => index += 1,
        }
    }
    None
}

pub(super) fn parse_function_call(expr: &str) -> Result<Option<(String, Vec<&str>)>, ToolsError> {
    let bytes = expr.as_bytes();
    let Some(open) = bytes.iter().position(|byte| *byte == b'(') else {
        return Ok(None);
    };
    if open == 0 {
        return Ok(None);
    }
    let name = expr[..open].trim();
    if !name
        .chars()
        .all(|character| character.is_ascii_alphanumeric() || matches!(character, '_' | '-' | ':'))
    {
        return Ok(None);
    }
    // Find the matching closing parenthesis; it must be the last character.
    let mut depth = 0usize;
    let mut quote: Option<u8> = None;
    let mut close = None;
    for (index, byte) in bytes.iter().enumerate().skip(open) {
        if let Some(active) = quote {
            if *byte == active {
                quote = None;
            }
            continue;
        }
        match byte {
            b'\'' | b'"' => quote = Some(*byte),
            b'(' => depth += 1,
            b')' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    close = Some(index);
                    break;
                }
            }
            _ => {}
        }
    }
    let Some(close) = close else {
        return Err(ToolsError::XPath {
            expression: expr.to_owned(),
            message: "unterminated function call".to_owned(),
        });
    };
    if !expr[close + 1..].trim().is_empty() {
        return Ok(None);
    }
    let inner = &expr[open + 1..close];
    let args = split_arguments(inner);
    Ok(Some((name.to_owned(), args)))
}

fn split_arguments(inner: &str) -> Vec<&str> {
    if inner.trim().is_empty() {
        return Vec::new();
    }
    let bytes = inner.as_bytes();
    let mut args = Vec::new();
    let mut start = 0usize;
    let mut quote: Option<u8> = None;
    let mut brackets = 0usize;
    let mut parens = 0usize;
    for (index, byte) in bytes.iter().enumerate() {
        if let Some(active) = quote {
            if *byte == active {
                quote = None;
            }
            continue;
        }
        match byte {
            b'\'' | b'"' => quote = Some(*byte),
            b'[' => brackets += 1,
            b']' => brackets = brackets.saturating_sub(1),
            b'(' => parens += 1,
            b')' => parens = parens.saturating_sub(1),
            b',' if brackets == 0 && parens == 0 => {
                args.push(inner[start..index].trim());
                start = index + 1;
            }
            _ => {}
        }
    }
    args.push(inner[start..].trim());
    args
}

pub(super) fn parse_operand(
    document: &Document,
    context: NodeId,
    text: &str,
    whole: &str,
) -> Result<Operand, ToolsError> {
    let text = text.trim();
    if text.is_empty() {
        return Err(xpath_err(whole, "missing operand"));
    }
    if let Some(value) = parse_string_literal(text) {
        return Ok(Operand::Literal(value));
    }
    if let Ok(number) = text.parse::<f64>() {
        return Ok(Operand::Number(number));
    }
    if let Some(attr) = text.strip_prefix('@') {
        if !is_name(attr) {
            return Err(xpath_err(whole, format!("invalid attribute name {attr:?}")));
        }
        let value = if document.node_kind(context) == Some(NodeKind::Element) {
            document.attr(context, attr).map(|value| value.into_owned())
        } else {
            None
        };
        return Ok(Operand::Attribute(value));
    }
    if looks_like_path(text) {
        let path = parse_path(text)?;
        let nodes = evaluate_path(document, context, &path, whole)?;
        return Ok(Operand::Nodes(nodes));
    }
    Err(unsupported(
        whole,
        format!("operand {text:?} is not supported"),
    ))
}

fn looks_like_path(text: &str) -> bool {
    text.starts_with('/')
        || text.starts_with('.')
        || text.starts_with('*')
        || text.contains('/')
        || text.contains('[')
        || is_name(text)
}

fn parse_string_literal(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    if bytes.len() < 2 {
        return None;
    }
    let quote = bytes[0];
    if quote != b'\'' && quote != b'"' || bytes[bytes.len() - 1] != quote {
        return None;
    }
    let inner = &text[1..text.len() - 1];
    let doubled = format!("{}{}", quote as char, quote as char);
    Some(inner.replace(&doubled, &(quote as char).to_string()))
}
