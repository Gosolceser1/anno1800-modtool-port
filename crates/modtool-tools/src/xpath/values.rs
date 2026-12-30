//! Values of nodes and their comparison.

use super::*;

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

pub(super) fn operand_truthy(_document: &Document, operand: &Operand) -> bool {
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

pub(super) fn compare_operands(
    document: &Document,
    left: &Operand,
    right: &Operand,
    operator: &str,
) -> bool {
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

pub(super) fn evaluate_function(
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
