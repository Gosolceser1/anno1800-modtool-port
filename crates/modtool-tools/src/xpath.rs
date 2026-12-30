//! A small XPath 1.0 subset evaluator for the legacy helper tools.
//!
//! The C# tools pass XPath strings to `XmlDocument.SelectNodes` /
//! `SelectSingleNode`. The new engine has a tolerant DOM but no XPath engine,
//! and the expressions actually used by the helpers and the AutoIt callers are
//! a small, well-defined subset:
//!
//! * absolute (`/ModOps/ModOp[...]`, `//Asset[...]`) and relative
//!   (`Values//FactoryInputs/*/Product`, `i/Name`) location paths;
//! * child (`/`) and descendant (`//`) axes, `.`, `..`, `*`, names, `text()`,
//!   `node()` and `comment()`;
//! * predicates with `=`, `!=`, `<`, `<=`, `>`, `>=`, positional
//!   `[1]`/`[last()]`, `and`, `or`, `not()`, `contains()`, `starts-with()`,
//!   `true()`/`false()`, `@attr`. The functions `normalize-space()`,
//!   `string-length()`, `string()`, `number()` and `boolean()` are available
//!   only as direct predicate expressions (boolean/truthiness context); they
//!   are not accepted as comparison operands. Anything outside this subset
//!   (for example `position() mod 2`, nested function calls in comparisons or
//!   XPath axes other than child/descendant/parent/self) returns a structured
//!   error.
//!
//! Examples recovered from the AutoIt callers and filter catalogue:
//!
//! * `//SplineData/v[Name='110934_103943']/ApproximationPoints/i`
//!   (`AssetFix -l`, AssetEditor_555:77245/76812)
//! * `//ModOp[Asset/Values/Standard/GUID="123"]`,
//!   `//ModOp[Item/Building="123"]`, `//ModOp[Item/Asset="123"]`,
//!   and deep trigger paths (`WatchDog` AddModToPck; AssetEditor_555:75903-75905,
//!   76370-76373)
//! * `Values//FactoryOutputs/*/Product` and
//!   `Values//../../Asset[./Template[contains(., 'FactoryBuilding')]]/Values/...`
//!   (`WatchDog` CreateResult; AssetEditor_555:43781/43801 and
//!   `ModTool_5.5/res/filter_all.txt`)
//! * `//Traders/Item[TraderName='...']` (WatchDog 5.55 SortList)
//! * `//EffectTargetGUIDs/Item/GUID` (WatchDog FindByTarget)
//!
//! Unsupported constructs return a structured error instead of panicking. The
//! original code either swallowed the exception (`ShowAll` printed an error and
//! wedged the GUI) or crashed the process; the new API reports the error and
//! the `WatchDog` command loop still signals completion.
//!
//! Notes on semantics:
//! * String values of elements ignore whitespace-only text nodes, matching a
//!   C# `XmlDocument` loaded with `PreserveWhitespace = false`.
//! * `//` on an attached context starts at the document, on a detached clone it
//!   starts at the clone's subtree, mirroring .NET's behaviour for detached
//!   nodes used by AssetFix `fixWorldMap`.
//! * Because the legacy data is mostly indentation-free and the tools only use
//!   simple predicates, node-set comparisons use the first node's value for
//!   function arguments and "any node matches" for comparisons.
//! * Positional predicates on a `//` step are applied to the whole step result
//!   in this implementation, whereas XPath 1.0 applies such a predicate per
//!   parent context. None of the recovered tool/AutoIt expressions use
//!   positional predicates on `//` (only `Item[1]`, `Item[last()]` on direct
//!   steps); `//X[1]` should not be relied on for exact XPath parity.

use std::collections::HashSet;

use modtool_core::asset_xml::{Document, NodeId, NodeKind};

use crate::common::{ToolsError, csharp_inner_text, is_insignificant_whitespace};

/// Evaluate `expression` with `context` as the context node and return all
/// matching nodes in evaluation order (document order for child/descendant
/// axes, deduplicated).
pub fn select_nodes(
    document: &Document,
    context: NodeId,
    expression: &str,
) -> Result<Vec<NodeId>, ToolsError> {
    if expression.trim().is_empty() {
        return Err(ToolsError::XPath {
            expression: expression.to_owned(),
            message: "empty expression".to_owned(),
        });
    }
    let path = parse_path(expression)?;
    evaluate_path(document, context, &path, expression)
}

/// Evaluate `expression` and return the first matching node.
pub fn select_single(
    document: &Document,
    context: NodeId,
    expression: &str,
) -> Result<Option<NodeId>, ToolsError> {
    Ok(select_nodes(document, context, expression)?
        .into_iter()
        .next())
}

// ---------------------------------------------------------------------------
// Path representation and parsing
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Axis {
    Child,
    DescendantOrSelf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum StepKind {
    SelfNode,
    Parent,
    Wildcard,
    Name(String),
    Text,
    Node,
    Comment,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Step {
    kind: StepKind,
    predicates: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Path {
    absolute: bool,
    steps: Vec<(Axis, Step)>,
}

fn xpath_err(expression: &str, message: impl Into<String>) -> ToolsError {
    ToolsError::XPath {
        expression: expression.to_owned(),
        message: message.into(),
    }
}

fn unsupported(expression: &str, message: impl Into<String>) -> ToolsError {
    ToolsError::UnsupportedXPath {
        expression: expression.to_owned(),
        message: message.into(),
    }
}

fn parse_path(expression: &str) -> Result<Path, ToolsError> {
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

fn is_name(text: &str) -> bool {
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

// ---------------------------------------------------------------------------
// Evaluation
// ---------------------------------------------------------------------------

fn is_attached(document: &Document, node: NodeId) -> bool {
    if node == document.root() {
        return true;
    }
    let mut cursor = node;
    while let Some(parent) = document.parent(cursor) {
        if parent == document.root() {
            return true;
        }
        cursor = parent;
    }
    false
}

fn evaluate_path(
    document: &Document,
    context: NodeId,
    path: &Path,
    expression: &str,
) -> Result<Vec<NodeId>, ToolsError> {
    let mut current: Vec<NodeId> = if path.absolute {
        if is_attached(document, context) {
            vec![document.root()]
        } else {
            // Detached clone: absolute paths in .NET resolve inside the clone's
            // own subtree (verified for AssetFix `fixWorldMap`).
            vec![context]
        }
    } else {
        vec![context]
    };

    for (axis, step) in &path.steps {
        let expanded: Vec<NodeId> = match axis {
            Axis::Child => current,
            Axis::DescendantOrSelf => {
                let mut set = Vec::new();
                let mut seen = HashSet::new();
                for node in &current {
                    if seen.insert(*node) {
                        set.push(*node);
                    }
                    for descendant in document.descendants(*node) {
                        if seen.insert(descendant) {
                            set.push(descendant);
                        }
                    }
                }
                set
            }
        };
        let mut candidates: Vec<NodeId> = Vec::new();
        let mut seen = HashSet::new();
        for node in expanded {
            match &step.kind {
                StepKind::SelfNode => push_unique(&mut candidates, &mut seen, node),
                StepKind::Parent => {
                    if let Some(parent) = document.parent(node) {
                        push_unique(&mut candidates, &mut seen, parent);
                    }
                }
                StepKind::Wildcard => {
                    for child in document.child_elements(node) {
                        push_unique(&mut candidates, &mut seen, child);
                    }
                }
                StepKind::Name(name) => {
                    for child in document.children_named(node, name) {
                        push_unique(&mut candidates, &mut seen, child);
                    }
                }
                StepKind::Text => {
                    for child in document.children(node) {
                        if document.node_kind(child) == Some(NodeKind::Text) {
                            push_unique(&mut candidates, &mut seen, child);
                        }
                    }
                }
                StepKind::Comment => {
                    for child in document.children(node) {
                        if document.node_kind(child) == Some(NodeKind::Comment) {
                            push_unique(&mut candidates, &mut seen, child);
                        }
                    }
                }
                StepKind::Node => {
                    for child in document.children(node) {
                        push_unique(&mut candidates, &mut seen, child);
                    }
                }
            }
        }
        for predicate in &step.predicates {
            let size = candidates.len();
            let mut kept = Vec::new();
            for (index, node) in candidates.iter().enumerate() {
                match evaluate_predicate(document, *node, index + 1, size, predicate, expression)? {
                    PredicateValue::Boolean(true) => kept.push(*node),
                    PredicateValue::Boolean(false) => {}
                    PredicateValue::Number(number) => {
                        if (number - (index + 1) as f64).abs() < f64::EPSILON {
                            kept.push(*node);
                        }
                    }
                }
            }
            candidates = kept;
        }
        current = candidates;
        if current.is_empty() {
            break;
        }
    }
    Ok(current)
}

fn push_unique(candidates: &mut Vec<NodeId>, seen: &mut HashSet<NodeId>, node: NodeId) {
    if seen.insert(node) {
        candidates.push(node);
    }
}

// ---------------------------------------------------------------------------
// Predicate expressions
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
enum PredicateValue {
    Boolean(bool),
    Number(f64),
}

#[derive(Debug, Clone)]
enum Operand {
    Nodes(Vec<NodeId>),
    Attribute(Option<String>),
    Literal(String),
    Number(f64),
}

fn evaluate_predicate(
    document: &Document,
    context: NodeId,
    position: usize,
    size: usize,
    expression: &str,
    whole: &str,
) -> Result<PredicateValue, ToolsError> {
    let expr = expression.trim();
    if expr.is_empty() {
        return Err(xpath_err(whole, "empty predicate"));
    }
    // Parenthesised boolean expressions.
    if let Some(inner) = strip_outer_parens(expr) {
        return evaluate_predicate(document, context, position, size, inner, whole);
    }
    if let Some(parts) = split_keyword(expr, "or") {
        for part in parts {
            if predicate_truthy(document, context, position, size, part, whole)? {
                return Ok(PredicateValue::Boolean(true));
            }
        }
        return Ok(PredicateValue::Boolean(false));
    }
    if let Some(parts) = split_keyword(expr, "and") {
        for part in parts {
            if !predicate_truthy(document, context, position, size, part, whole)? {
                return Ok(PredicateValue::Boolean(false));
            }
        }
        return Ok(PredicateValue::Boolean(true));
    }
    if let Some((name, args)) = parse_function_call(expr)? {
        let lower = name.to_ascii_lowercase();
        match lower.as_str() {
            "not" => {
                if args.len() != 1 {
                    return Err(xpath_err(whole, "not() takes one argument"));
                }
                let inner = evaluate_predicate(document, context, position, size, args[0], whole)?;
                let truthy = match inner {
                    PredicateValue::Boolean(value) => value,
                    PredicateValue::Number(number) => number != 0.0 && !number.is_nan(),
                };
                return Ok(PredicateValue::Boolean(!truthy));
            }
            "contains" | "starts-with" | "normalize-space" | "string-length" | "string"
            | "number" | "boolean" => {
                let value =
                    evaluate_function(document, context, position, size, &lower, &args, whole)?;
                return Ok(value);
            }
            "last" => {
                if !args.is_empty() {
                    return Err(xpath_err(whole, "last() takes no arguments"));
                }
                return Ok(PredicateValue::Number(size as f64));
            }
            "position" => {
                if !args.is_empty() {
                    return Err(xpath_err(whole, "position() takes no arguments"));
                }
                return Ok(PredicateValue::Number(position as f64));
            }
            "true" | "false" => {
                if !args.is_empty() {
                    return Err(xpath_err(whole, "true()/false() take no arguments"));
                }
                return Ok(PredicateValue::Boolean(lower == "true"));
            }
            other => {
                return Err(unsupported(
                    whole,
                    format!("function {other}() is not supported"),
                ));
            }
        }
    }
    if let Some((lhs, operator, rhs)) = split_comparison(expr) {
        let left = parse_operand(document, context, lhs, whole)?;
        let right = parse_operand(document, context, rhs, whole)?;
        return Ok(PredicateValue::Boolean(compare_operands(
            document, &left, &right, operator,
        )));
    }
    // Bare numeric literal.
    if let Ok(number) = expr.parse::<f64>() {
        return Ok(PredicateValue::Number(number));
    }
    // Bare path or attribute: true when the node-set is non-empty / attribute
    // exists.
    let operand = parse_operand(document, context, expr, whole)?;
    Ok(PredicateValue::Boolean(operand_truthy(document, &operand)))
}

fn predicate_truthy(
    document: &Document,
    context: NodeId,
    position: usize,
    size: usize,
    expression: &str,
    whole: &str,
) -> Result<bool, ToolsError> {
    match evaluate_predicate(document, context, position, size, expression, whole)? {
        PredicateValue::Boolean(value) => Ok(value),
        PredicateValue::Number(number) => Ok(number != 0.0 && !number.is_nan()),
    }
}

fn strip_outer_parens(expr: &str) -> Option<&str> {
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
fn split_keyword<'a>(expr: &'a str, keyword: &str) -> Option<Vec<&'a str>> {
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

fn split_comparison(expr: &str) -> Option<(&str, &str, &str)> {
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

fn parse_function_call(expr: &str) -> Result<Option<(String, Vec<&str>)>, ToolsError> {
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

fn parse_operand(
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

fn operand_values(document: &Document, operand: &Operand) -> Vec<String> {
    match operand {
        Operand::Nodes(nodes) => nodes
            .iter()
            .map(|node| node_string_value(document, *node))
            .collect(),
        Operand::Attribute(Some(value)) => vec![value.clone()],
        Operand::Attribute(None) => Vec::new(),
        Operand::Literal(value) => vec![value.clone()],
        Operand::Number(number) => vec![format_xpath_number(*number)],
    }
}

fn node_string_value(document: &Document, node: NodeId) -> String {
    match document.node_kind(node) {
        Some(NodeKind::Comment) => document.comment(node).unwrap_or("").to_owned(),
        Some(NodeKind::ProcessingInstruction) => document
            .processing_instruction(node)
            .map(|(_, data)| data.to_owned())
            .unwrap_or_default(),
        _ => csharp_inner_text(document, node),
    }
}

fn operand_truthy(_document: &Document, operand: &Operand) -> bool {
    match operand {
        Operand::Nodes(nodes) => !nodes.is_empty(),
        Operand::Attribute(value) => value.is_some(),
        Operand::Literal(value) => !value.is_empty(),
        Operand::Number(number) => *number != 0.0 && !number.is_nan(),
    }
}

fn operand_as_number(document: &Document, operand: &Operand) -> f64 {
    match operand {
        Operand::Number(number) => *number,
        other => operand_values(document, other)
            .first()
            .map(|value| xpath_number(value))
            .unwrap_or(f64::NAN),
    }
}

fn operand_as_string(document: &Document, operand: &Operand) -> String {
    match operand {
        Operand::Literal(value) => value.clone(),
        Operand::Number(number) => format_xpath_number(*number),
        Operand::Attribute(Some(value)) => value.clone(),
        Operand::Attribute(None) => String::new(),
        Operand::Nodes(_) => operand_values(document, operand)
            .into_iter()
            .next()
            .unwrap_or_default(),
    }
}

fn xpath_number(value: &str) -> f64 {
    value.trim().parse::<f64>().unwrap_or(f64::NAN)
}

fn format_xpath_number(number: f64) -> String {
    if number.is_nan() {
        "NaN".to_owned()
    } else if number.is_infinite() {
        if number.is_sign_negative() {
            "-Infinity".to_owned()
        } else {
            "Infinity".to_owned()
        }
    } else if number == number.trunc() && number.abs() < 1e15 {
        format!("{}", number as i64)
    } else {
        format!("{number}")
    }
}

fn compare_operands(document: &Document, left: &Operand, right: &Operand, operator: &str) -> bool {
    let numeric = matches!(left, Operand::Number(_)) || matches!(right, Operand::Number(_));
    if numeric {
        let left_values = operand_values(document, left);
        let right_values = operand_values(document, right);
        let right_number = operand_as_number(document, right);
        let left_number = operand_as_number(document, left);
        return match operator {
            "=" => {
                if matches!(left, Operand::Number(_)) && matches!(right, Operand::Number(_)) {
                    left_number == right_number
                } else if matches!(left, Operand::Number(_)) {
                    right_values.iter().any(|value| {
                        let number = xpath_number(value);
                        !number.is_nan() && number == left_number
                    })
                } else if matches!(right, Operand::Number(_)) {
                    left_values.iter().any(|value| {
                        let number = xpath_number(value);
                        !number.is_nan() && number == right_number
                    })
                } else {
                    left_number == right_number
                }
            }
            "!=" => {
                if matches!(left, Operand::Number(_)) && matches!(right, Operand::Number(_)) {
                    left_number != right_number
                } else if matches!(left, Operand::Number(_)) {
                    right_values.iter().any(|value| {
                        let number = xpath_number(value);
                        !number.is_nan() && number != left_number
                    })
                } else if matches!(right, Operand::Number(_)) {
                    left_values.iter().any(|value| {
                        let number = xpath_number(value);
                        !number.is_nan() && number != right_number
                    })
                } else {
                    left_number != right_number
                }
            }
            "<" => left_number < right_number,
            "<=" => left_number <= right_number,
            ">" => left_number > right_number,
            ">=" => left_number >= right_number,
            _ => false,
        };
    }
    let left_values = operand_values(document, left);
    let right_values = operand_values(document, right);
    match operator {
        "=" => left_values
            .iter()
            .any(|left| right_values.iter().any(|right| left == right)),
        "!=" => {
            if left_values.is_empty() || right_values.is_empty() {
                false
            } else {
                left_values
                    .iter()
                    .any(|left| right_values.iter().any(|right| left != right))
            }
        }
        "<" | "<=" | ">" | ">=" => {
            let left_number = left_values
                .first()
                .map(|value| xpath_number(value))
                .unwrap_or(f64::NAN);
            let right_number = right_values
                .first()
                .map(|value| xpath_number(value))
                .unwrap_or(f64::NAN);
            match operator {
                "<" => left_number < right_number,
                "<=" => left_number <= right_number,
                ">" => left_number > right_number,
                ">=" => left_number >= right_number,
                _ => false,
            }
        }
        _ => false,
    }
}

fn evaluate_function(
    document: &Document,
    context: NodeId,
    position: usize,
    size: usize,
    name: &str,
    args: &[&str],
    whole: &str,
) -> Result<PredicateValue, ToolsError> {
    let operand = |text: &str| parse_operand(document, context, text, whole);
    match name {
        "contains" => {
            if args.len() != 2 {
                return Err(xpath_err(whole, "contains() takes two arguments"));
            }
            let haystack = operand_as_string(document, &operand(args[0])?);
            let needle = operand_as_string(document, &operand(args[1])?);
            Ok(PredicateValue::Boolean(haystack.contains(&needle)))
        }
        "starts-with" => {
            if args.len() != 2 {
                return Err(xpath_err(whole, "starts-with() takes two arguments"));
            }
            let haystack = operand_as_string(document, &operand(args[0])?);
            let needle = operand_as_string(document, &operand(args[1])?);
            Ok(PredicateValue::Boolean(haystack.starts_with(&needle)))
        }
        "normalize-space" => {
            let text = if let Some(arg) = args.first() {
                operand_as_string(document, &operand(arg)?)
            } else {
                node_string_value(document, context)
            };
            let normalized = text.split_whitespace().collect::<Vec<_>>().join(" ");
            Ok(PredicateValue::Boolean(normalized.is_empty()))
        }
        "string-length" => {
            let text = if let Some(arg) = args.first() {
                operand_as_string(document, &operand(arg)?)
            } else {
                node_string_value(document, context)
            };
            Ok(PredicateValue::Number(text.encode_utf16().count() as f64))
        }
        "string" => {
            let text = if let Some(arg) = args.first() {
                operand_as_string(document, &operand(arg)?)
            } else {
                node_string_value(document, context)
            };
            Ok(PredicateValue::Boolean(!text.is_empty()))
        }
        "number" => {
            let text = if let Some(arg) = args.first() {
                operand_as_string(document, &operand(arg)?)
            } else {
                node_string_value(document, context)
            };
            Ok(PredicateValue::Number(xpath_number(&text)))
        }
        "boolean" => {
            let value = if let Some(arg) = args.first() {
                operand_truthy(document, &operand(arg)?)
            } else {
                true
            };
            Ok(PredicateValue::Boolean(value))
        }
        _ => {
            let _ = (position, size);
            Err(unsupported(
                whole,
                format!("function {name}() is not supported"),
            ))
        }
    }
}

// Silence unused warnings for helpers kept for completeness of the subset.
#[allow(dead_code)]
fn _unused(document: &Document, node: NodeId) -> bool {
    document
        .text_content(node)
        .is_some_and(|text| is_insignificant_whitespace(&text))
}
