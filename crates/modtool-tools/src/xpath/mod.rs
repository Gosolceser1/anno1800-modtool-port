//! The part of XPath 1.0 that the program uses on our own XML documents:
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
//! Notes on semantics:
//! * String values of elements ignore whitespace-only text nodes, matching a
//!   C# `XmlDocument` loaded with `PreserveWhitespace = false`.
//! * `//` on an attached context starts at the document, on a detached clone it
//!   starts at the clone's subtree, mirroring .NET's behaviour for detached
//!   nodes used by AssetFix `fixWorldMap`.
//! * A function argument uses the first node, a comparison any node.
//! * A position (`[1]`) on a `//` step counts over the whole result.

use std::collections::HashSet;

use modtool_core::asset_xml::{Document, NodeId, NodeKind};

use crate::common::{ToolsError, csharp_inner_text};

mod expression;
mod path;
mod values;

use expression::*;
use path::*;
use values::*;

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
