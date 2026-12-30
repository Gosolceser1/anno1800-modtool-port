//! Steps and axes of a location path.

use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Axis {
    Child,
    DescendantOrSelf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum StepKind {
    SelfNode,
    Parent,
    Wildcard,
    Name(String),
    Text,
    Node,
    Comment,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Step {
    pub(super) kind: StepKind,
    pub(super) predicates: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Path {
    pub(super) absolute: bool,
    pub(super) steps: Vec<(Axis, Step)>,
}

pub(super) fn xpath_err(expression: &str, message: impl Into<String>) -> ToolsError {
    ToolsError::XPath {
        expression: expression.to_owned(),
        message: message.into(),
    }
}

pub(super) fn unsupported(expression: &str, message: impl Into<String>) -> ToolsError {
    ToolsError::UnsupportedXPath {
        expression: expression.to_owned(),
        message: message.into(),
    }
}

pub(super) fn parse_path(expression: &str) -> Result<Path, ToolsError> {
    let expr = expression.trim();
    if expr.is_empty() {
        return Err(xpath_err(expression, "empty expression"));
    }
    let (absolute, first_axis, rest) = if let Some(rest) = expr.strip_prefix("//") {
        (true, Axis::DescendantOrSelf, rest)
    } else if let Some(rest) = expr.strip_prefix('/') {
        (true, Axis::Child, rest)
    } else {
        (false, Axis::Child, expr)
    };
    if rest.trim().is_empty() {
        return Err(xpath_err(expression, "path has no steps"));
    }
    let segments = split_path_segments(rest, expression)?;
    let mut steps = Vec::with_capacity(segments.len());
    for (index, (axis, segment)) in segments.into_iter().enumerate() {
        let axis = if index == 0 { first_axis } else { axis };
        let step = parse_step(segment.trim(), expression)?;
        steps.push((axis, step));
    }
    Ok(Path { absolute, steps })
}

/// Split a path body into `(axis-before-this-segment, segment)` pairs. The axis
/// of the first segment is ignored (the caller supplies the leading axis).
fn split_path_segments<'a>(
    body: &'a str,
    expression: &str,
) -> Result<Vec<(Axis, &'a str)>, ToolsError> {
    let mut segments = Vec::new();
    let mut quote: Option<char> = None;
    let mut brackets = 0usize;
    let mut parens = 0usize;
    let mut pending_axis = Axis::Child;
    let mut segment_start = 0usize;
    let mut chars = body.char_indices().peekable();
    while let Some((index, character)) = chars.next() {
        if let Some(active) = quote {
            if character == active {
                // XPath 1.0 has no escaping; accept a doubled quote as an
                // extension so names containing quotes can be expressed.
                if chars.peek().is_some_and(|(_, next)| *next == active) {
                    chars.next();
                } else {
                    quote = None;
                }
            }
            continue;
        }
        match character {
            '\'' | '"' => {
                quote = Some(character);
            }
            '[' => {
                brackets += 1;
            }
            ']' => {
                brackets = brackets.saturating_sub(1);
            }
            '(' => {
                parens += 1;
            }
            ')' => {
                parens = parens.saturating_sub(1);
            }
            '/' if brackets == 0 && parens == 0 => {
                let segment = body[segment_start..index].trim();
                if segment.is_empty() {
                    return Err(xpath_err(
                        expression,
                        format!("empty path step near byte {index}"),
                    ));
                }
                segments.push((pending_axis, segment));
                if chars.peek().is_some_and(|(_, next)| *next == '/') {
                    chars.next();
                    pending_axis = Axis::DescendantOrSelf;
                    segment_start = index + 2;
                } else {
                    pending_axis = Axis::Child;
                    segment_start = index + 1;
                }
            }
            _ => {}
        }
    }
    let segment = body[segment_start..].trim();
    if segment.is_empty() {
        return Err(xpath_err(expression, "path ends with '/'"));
    }
    segments.push((pending_axis, segment));
    Ok(segments)
}

fn parse_step(segment: &str, expression: &str) -> Result<Step, ToolsError> {
    if segment.is_empty() {
        return Err(xpath_err(expression, "empty step"));
    }
    // Find the first top-level `[`; everything before it is the node test.
    let mut base_end = segment.len();
    let mut brackets = 0usize;
    let mut parens = 0usize;
    let mut quote: Option<char> = None;
    for (index, character) in segment.char_indices() {
        if let Some(active) = quote {
            if character == active {
                quote = None;
            }
            continue;
        }
        match character {
            '\'' | '"' => quote = Some(character),
            '(' => parens += 1,
            ')' => parens = parens.saturating_sub(1),
            '[' if brackets == 0 && parens == 0 => {
                base_end = index;
                break;
            }
            '[' => brackets += 1,
            ']' => brackets = brackets.saturating_sub(1),
            _ => {}
        }
    }
    let base = segment[..base_end].trim();
    if base.is_empty() {
        return Err(xpath_err(
            expression,
            format!("path step has no node test: {segment:?}"),
        ));
    }
    let kind = match base {
        "." => StepKind::SelfNode,
        ".." => StepKind::Parent,
        "*" => StepKind::Wildcard,
        "text()" => StepKind::Text,
        "node()" => StepKind::Node,
        "comment()" => StepKind::Comment,
        name if is_name(name) => StepKind::Name(name.to_owned()),
        other => {
            return Err(unsupported(
                expression,
                format!("path step {other:?} is not supported"),
            ));
        }
    };
    let predicates = parse_predicates(&segment[base_end..], expression)?;
    Ok(Step { kind, predicates })
}

pub(super) fn is_name(text: &str) -> bool {
    !text.is_empty()
        && text.chars().all(|character| {
            character.is_alphanumeric() || matches!(character, '_' | '-' | '.' | ':')
        })
        && !text.starts_with('@')
        && !text.contains('(')
        && !text.contains('[')
        && !text.contains(']')
        && !text.contains('/')
}

fn parse_predicates(mut rest: &str, expression: &str) -> Result<Vec<String>, ToolsError> {
    let mut predicates = Vec::new();
    loop {
        rest = rest.trim_start();
        if rest.is_empty() {
            return Ok(predicates);
        }
        if !rest.starts_with('[') {
            return Err(xpath_err(
                expression,
                format!("unexpected text after node test: {rest:?}"),
            ));
        }
        let bytes = rest.as_bytes();
        let mut depth = 0usize;
        let mut quote: Option<char> = None;
        let mut end = None;
        for (index, character) in rest.char_indices() {
            if let Some(active) = quote {
                if character == active {
                    quote = None;
                }
                continue;
            }
            match character {
                '\'' | '"' => quote = Some(character),
                '[' => depth += 1,
                ']' => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        end = Some(index);
                        break;
                    }
                }
                _ => {}
            }
        }
        let Some(end) = end else {
            return Err(xpath_err(expression, "unterminated predicate '['"));
        };
        let content = &rest[1..end];
        if content.trim().is_empty() {
            return Err(xpath_err(expression, "empty predicate"));
        }
        predicates.push(content.trim().to_owned());
        rest = &rest[end + 1..];
        let _ = bytes;
    }
}
