//! What `WatchDog.exe` does for `FILTERXML`: find assets by the values below
//! an XPath expression. Supports the expressions of `filter_all.txt`.

use std::collections::HashSet;

use modtool_core::asset_xml::{Document, NodeId, NodeKind};

fn split_arguments(inner: &str) -> Vec<&str> {
    let mut args = Vec::new();
    let mut depth = 0usize;
    let mut quote: Option<char> = None;
    let mut start = 0usize;
    for (index, ch) in inner.char_indices() {
        if let Some(active) = quote {
            if ch == active {
                quote = None;
            }
            continue;
        }
        match ch {
            '\'' | '"' => quote = Some(ch),
            '(' | '[' => depth += 1,
            ')' | ']' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                args.push(inner[start..index].trim());
                start = index + 1;
            }
            _ => {}
        }
    }
    args.push(inner[start..].trim());
    args
}

fn string_literal(text: &str) -> Option<String> {
    let text = text.trim();
    let bytes = text.as_bytes();
    if bytes.len() >= 2 {
        let first = bytes[0] as char;
        let last = bytes[bytes.len() - 1] as char;
        if (first == '\'' || first == '"') && first == last {
            return Some(
                text[1..text.len() - 1]
                    .replace("''", "'")
                    .replace("\"\"", "\""),
            );
        }
    }
    None
}

/// `csharp_inner_text`: concatenated descendant text/CDATA, ignoring
/// whitespace-only text nodes (WatchDog `CreateResult` semantics).
fn inner_text(document: &Document, node: NodeId) -> String {
    let mut text = String::new();
    match document.node_kind(node) {
        Some(NodeKind::Text) | Some(NodeKind::CData) => {
            text.push_str(&document.text_content(node).unwrap_or_default());
        }
        Some(NodeKind::Element) => {
            for descendant in document.descendants(node) {
                match document.node_kind(descendant) {
                    Some(NodeKind::Text) => {
                        let value = document.text_content(descendant).unwrap_or_default();
                        if !value.chars().all(|c| matches!(c, ' ' | '\t' | '\r' | '\n')) {
                            text.push_str(&value);
                        }
                    }
                    Some(NodeKind::CData) => {
                        text.push_str(&document.text_content(descendant).unwrap_or_default());
                    }
                    _ => {}
                }
            }
        }
        _ => {}
    }
    text
}

#[derive(Debug, Clone)]
enum StepKind {
    SelfNode,
    Parent,
    Wildcard,
    Name(String),
}

#[derive(Debug, Clone)]
struct Step {
    kind: StepKind,
    predicates: Vec<String>,
}

fn push_unique(out: &mut Vec<NodeId>, seen: &mut HashSet<NodeId>, node: NodeId) {
    if seen.insert(node) {
        out.push(node);
    }
}

fn split_path_segments(body: &str) -> Result<Vec<(bool, String)>, String> {
    let mut segments = Vec::new();
    let mut quote: Option<char> = None;
    let mut brackets = 0usize;
    let mut parens = 0usize;
    let mut pending_desc = false;
    let mut start = 0usize;
    let mut chars = body.char_indices().peekable();
    while let Some((index, ch)) = chars.next() {
        if let Some(active) = quote {
            if ch == active {
                quote = None;
            }
            continue;
        }
        match ch {
            '\'' | '"' => quote = Some(ch),
            '[' => brackets += 1,
            ']' => brackets = brackets.saturating_sub(1),
            '(' => parens += 1,
            ')' => parens = parens.saturating_sub(1),
            '/' if brackets == 0 && parens == 0 => {
                let segment = body[start..index].trim();
                if segment.is_empty() {
                    return Err(format!("empty path step near byte {index}"));
                }
                segments.push((pending_desc, segment.to_owned()));
                if chars.peek().is_some_and(|(_, next)| *next == '/') {
                    chars.next();
                    pending_desc = true;
                    start = index + 2;
                } else {
                    pending_desc = false;
                    start = index + 1;
                }
            }
            _ => {}
        }
    }
    let segment = body[start..].trim();
    if segment.is_empty() {
        return Err("path ends with '/'".to_owned());
    }
    segments.push((pending_desc, segment.to_owned()));
    Ok(segments)
}

fn parse_step(segment: &str) -> Result<Step, String> {
    let mut base_end = segment.len();
    let mut quote: Option<char> = None;
    let mut parens = 0usize;
    for (index, ch) in segment.char_indices() {
        if let Some(active) = quote {
            if ch == active {
                quote = None;
            }
            continue;
        }
        match ch {
            '\'' | '"' => quote = Some(ch),
            '(' => parens += 1,
            ')' => parens = parens.saturating_sub(1),
            '[' if parens == 0 => {
                base_end = index;
                break;
            }
            _ => {}
        }
    }
    let base = segment[..base_end].trim();
    let kind = match base {
        "." => StepKind::SelfNode,
        ".." => StepKind::Parent,
        "*" => StepKind::Wildcard,
        name if !name.is_empty()
            && name
                .chars()
                .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.' | ':')) =>
        {
            StepKind::Name(name.to_owned())
        }
        other => return Err(format!("unsupported path step {other:?}")),
    };
    let mut predicates = Vec::new();
    let mut rest = segment[base_end..].trim_start();
    while !rest.is_empty() {
        if !rest.starts_with('[') {
            return Err(format!("unexpected text after node test: {rest:?}"));
        }
        let mut depth = 0usize;
        let mut quote: Option<char> = None;
        let mut end = None;
        for (index, ch) in rest.char_indices() {
            if let Some(active) = quote {
                if ch == active {
                    quote = None;
                }
                continue;
            }
            match ch {
                '\'' | '"' => quote = Some(ch),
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
            return Err("unterminated predicate '['".to_owned());
        };
        let content = rest[1..end].trim();
        if content.is_empty() {
            return Err("empty predicate".to_owned());
        }
        predicates.push(content.to_owned());
        rest = rest[end + 1..].trim_start();
    }
    Ok(Step { kind, predicates })
}

/// Evaluate a relative/absolute XPath expression in the WatchDog subset used
/// by the filter catalogue (`Values//InputAmountUpgrade/Item//Product`,
/// `*/../../Template`, `../../Asset[./Template[contains(., 'Ship')]]/…`).
fn select_nodes(
    document: &Document,
    context: NodeId,
    expression: &str,
) -> Result<Vec<NodeId>, String> {
    let expr = expression.trim();
    if expr.is_empty() {
        return Err("empty expression".to_owned());
    }
    let (absolute, first_desc, rest) = if let Some(rest) = expr.strip_prefix("//") {
        (true, true, rest)
    } else if let Some(rest) = expr.strip_prefix('/') {
        (true, false, rest)
    } else {
        (false, false, expr)
    };
    let segments = split_path_segments(rest)?;
    if segments.is_empty() {
        return Err("path has no steps".to_owned());
    }
    let mut current: Vec<NodeId> = if absolute {
        vec![document.root()]
    } else {
        vec![context]
    };
    for (index, (segment_desc, segment)) in segments.iter().enumerate() {
        let descendant = if index == 0 {
            first_desc
        } else {
            *segment_desc
        };
        let step = parse_step(segment)?;
        let expanded: Vec<NodeId> = if descendant {
            let mut set = Vec::new();
            let mut seen = HashSet::new();
            for &node in &current {
                push_unique(&mut set, &mut seen, node);
                for child in document.descendants(node) {
                    push_unique(&mut set, &mut seen, child);
                }
            }
            set
        } else {
            current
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
            }
        }
        for predicate in &step.predicates {
            let size = candidates.len();
            let mut kept = Vec::new();
            for (position, &node) in candidates.iter().enumerate() {
                if evaluate_predicate(document, node, position + 1, size, predicate)? {
                    kept.push(node);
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

fn relative_values(
    document: &Document,
    context: NodeId,
    path: &str,
) -> Result<Vec<String>, String> {
    let path = path.trim();
    if path == "." || path.is_empty() {
        return Ok(vec![inner_text(document, context)]);
    }
    let nodes = select_nodes(document, context, path)?;
    Ok(nodes
        .into_iter()
        .map(|node| inner_text(document, node))
        .collect())
}

/// Predicate evaluator for the catalogue subset: `[1]`, `[last()]`,
/// `[contains(., 'x')]`, `[contains(path, 'x')]`,
/// `[path contains(., 'x')]` (sugar used by `Asset[Template contains(., 'Ship')]`)
/// and `[path = 'x']` / `[path != 'x']`.
fn evaluate_predicate(
    document: &Document,
    node: NodeId,
    position: usize,
    size: usize,
    predicate: &str,
) -> Result<bool, String> {
    let expr = predicate.trim();
    if let Ok(number) = expr.parse::<usize>() {
        return Ok(number == position);
    }
    if expr == "last()" {
        return Ok(position == size);
    }
    // A nested path with predicates (`./Template[contains(., 'Ship')]`,
    // `Template[contains(., 'Ship')]`) is true when it selects any node.
    if has_top_level_bracket(expr) {
        return Ok(!select_nodes(document, node, expr)?.is_empty());
    }
    // `path contains(., 'x')` sugar (70800-style AutoIt/hand-written path).
    if let Some(open) = expr.find("contains(")
        && open > 0
        && expr.ends_with(')')
        && !expr.starts_with("contains(")
    {
        let left_path = expr[..open].trim();
        let call = &expr[open..];
        let inner = &call["contains(".len()..call.len() - 1];
        let args = split_arguments(inner);
        if args.len() == 2 {
            let needle = string_literal(args[1])
                .ok_or_else(|| format!("unsupported contains() argument {:?}", args[1]))?;
            let contexts: Vec<NodeId> = if left_path.is_empty() || left_path == "." {
                vec![node]
            } else {
                select_nodes(document, node, left_path)?
            };
            let subject = args[0].trim();
            for context in contexts {
                for value in relative_values(document, context, subject)? {
                    if value.contains(&needle) {
                        return Ok(true);
                    }
                }
            }
            return Ok(false);
        }
        return Err(format!("unsupported predicate {expr:?}"));
    }
    if let Some(inner) = expr
        .strip_prefix("contains(")
        .and_then(|rest| rest.strip_suffix(')'))
    {
        let args = split_arguments(inner);
        if args.len() == 2 {
            let needle = string_literal(args[1])
                .ok_or_else(|| format!("unsupported contains() argument {:?}", args[1]))?;
            for value in relative_values(document, node, args[0])? {
                if value.contains(&needle) {
                    return Ok(true);
                }
            }
            return Ok(false);
        }
        return Err(format!("unsupported predicate {expr:?}"));
    }
    // Top-level `=` / `!=` comparison.
    if let Some((left, operator, right)) = split_comparison(expr) {
        let expected = string_literal(right)
            .ok_or_else(|| format!("unsupported comparison operand {:?}", right))?;
        let values = relative_values(document, node, left)?;
        return Ok(match operator {
            "=" => values.iter().any(|value| value.trim() == expected),
            "!=" => values.iter().all(|value| value.trim() != expected),
            _ => false,
        });
    }
    Err(format!("unsupported predicate {expr:?}"))
}

/// Whether `expr` contains a `[` outside quotes and parentheses (a nested
/// path with a predicate).
fn has_top_level_bracket(expr: &str) -> bool {
    let mut quote: Option<char> = None;
    let mut parens = 0usize;
    for ch in expr.chars() {
        if let Some(active) = quote {
            if ch == active {
                quote = None;
            }
            continue;
        }
        match ch {
            '\'' | '"' => quote = Some(ch),
            '(' => parens += 1,
            ')' => parens = parens.saturating_sub(1),
            '[' if parens == 0 => return true,
            _ => {}
        }
    }
    false
}

fn split_comparison(expr: &str) -> Option<(&str, &str, &str)> {
    let mut quote: Option<char> = None;
    let mut parens = 0usize;
    let bytes = expr.as_bytes();
    let mut index = 0usize;
    while index < bytes.len() {
        let ch = bytes[index] as char;
        if let Some(active) = quote {
            if ch == active {
                quote = None;
            }
            index += 1;
            continue;
        }
        match ch {
            '\'' | '"' => quote = Some(ch),
            '(' => parens += 1,
            ')' => parens = parens.saturating_sub(1),
            '!' if parens == 0 && bytes.get(index + 1) == Some(&b'=') => {
                return Some((expr[..index].trim(), "!=", expr[index + 2..].trim()));
            }
            '=' if parens == 0 => {
                return Some((expr[..index].trim(), "=", expr[index + 1..].trim()));
            }
            _ => {}
        }
        index += 1;
    }
    None
}

/// WatchDog template groups (`G_ALL_*`, `group_templates`).
fn group_templates(command: &str) -> Option<Vec<&'static str>> {
    const PRODUCTS: &[&str] = &["Product"];
    const FARMS: &[&str] = &[
        "FarmBuilding",
        "FreeAreaBuilding",
        "HeavyFreeAreaBuilding",
        "FreeAreaRecipeBuilding",
        "FarmBuilding_Arctic",
        "HeavyFreeAreaBuilding_Arctic",
        "FreeAreaBuilding_Arctic",
    ];
    const FACTORIES: &[&str] = &[
        "FactoryBuilding7",
        "FactoryBuilding7_Arctic",
        "HeavyFactoryBuilding",
        "SlotFactoryBuilding7",
        "SlotFactoryBuilding7_Arctic",
        "FactoryBuilding7_BuildPermit",
    ];
    const ITEMS: &[&str] = &[
        "GuildhouseItem",
        "HarborOfficeItem",
        "ShipSpecialist",
        "TownhallItem",
        "VehicleItem",
        "CultureItem",
        "QuestItem",
        "ItemSpecialAction",
    ];
    const VEHICLES: &[&str] = &["TradeShip", "AirShip", "TradeShipPermit", "WarShip"];
    const PUBLIC: &[&str] = &[
        "PowerplantBuilding",
        "PublicServiceBuilding",
        "PublicServiceBuildingWithBus",
        "CityInstitutionBuilding",
        "CityInstitutionBuilding_Africa",
        "CultureBuilding",
        "HarborDepot",
        "HarborLandingStage7",
        "HarborLandingStage7_BuildPermit",
        "DocklandStorageModule",
        "HarborWarehouse7",
        "Warehouse",
        "Guildhouse",
        "Heater_Arctic",
        "Market",
    ];
    const SKINS: &[&str] = &["Skin"];
    let mut values: Vec<&'static str> = Vec::new();
    match command {
        "*" => {
            values.extend_from_slice(PRODUCTS);
            values.extend_from_slice(FARMS);
            values.extend_from_slice(FACTORIES);
            values.extend_from_slice(ITEMS);
            values.extend_from_slice(VEHICLES);
            values.extend_from_slice(PUBLIC);
            values.extend_from_slice(SKINS);
        }
        ";Product" => values.extend_from_slice(PRODUCTS),
        ";Farm" => values.extend_from_slice(FARMS),
        ";Factory" => values.extend_from_slice(FACTORIES),
        ";Item" => values.extend_from_slice(ITEMS),
        ";Vehicle" => values.extend_from_slice(VEHICLES),
        ";Public" => values.extend_from_slice(PUBLIC),
        ";Skin" => values.extend_from_slice(SKINS),
        _ => return None,
    }
    Some(values)
}

/// WatchDog `CreateResult` comparison operator (`parse_comparison`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Comparison {
    IsTrue,
    IsFalse,
    Contains,
    DoesNotContain,
    IsEqualTo,
    IsNotEqualTo,
    GreaterThan,
    LesserThan,
}

impl Comparison {
    fn parse(text: &str) -> Option<Self> {
        match text {
            "is true" => Some(Self::IsTrue),
            "is false" => Some(Self::IsFalse),
            "contains" => Some(Self::Contains),
            "does not contain" => Some(Self::DoesNotContain),
            "is equal to" => Some(Self::IsEqualTo),
            "is not equal to" => Some(Self::IsNotEqualTo),
            "greater than" => Some(Self::GreaterThan),
            "lesser than" => Some(Self::LesserThan),
            _ => None,
        }
    }

    fn is_negative(self) -> bool {
        matches!(self, Self::DoesNotContain | Self::IsNotEqualTo)
    }
}

/// Execute the WatchDog `CreateResult` filter on `document`:
/// `command` is `*` or `;Product`…`;Skin`, `xpath` is the `Values//…`
/// expression, `value`/`comparison` the filter value and operator.
pub fn find_assets_by_xml(
    document: &Document,
    command: &str,
    xpath: &str,
    value: &str,
    comparison: &str,
) -> Result<Vec<String>, String> {
    let templates =
        group_templates(command).ok_or_else(|| format!("unknown filter group {command:?}"))?;
    let comparison = Comparison::parse(comparison)
        .ok_or_else(|| format!("unsupported comparison {comparison:?}"))?;
    let needle = value.to_lowercase();
    let wanted: HashSet<&str> = templates.iter().copied().collect();
    let root = document
        .root_element()
        .ok_or("document has no root element")?;
    let mut assets = Vec::new();
    if document.name(root) == Some("Asset") {
        assets.push(root);
    }
    assets.extend(document.descendants_named(root, "Asset"));
    let mut hits = Vec::new();
    for node in assets {
        let matches_template = document
            .children_named(node, "Template")
            .any(|child| wanted.contains(inner_text(document, child).as_str()));
        if !matches_template {
            continue;
        }
        let guid = document
            .find_path(node, &["Values", "Standard", "GUID"])
            .map(|guid_node| inner_text(document, guid_node))
            .ok_or("asset has no Values/Standard/GUID")?;
        let selected = select_nodes(document, node, xpath)?;
        let mut positive_match = false;
        let mut negative_violation = false;
        for item in selected {
            let inner = inner_text(document, item);
            if inner.is_empty() {
                continue;
            }
            match comparison {
                Comparison::IsTrue => {
                    if inner == "1" {
                        positive_match = true;
                    }
                }
                Comparison::IsFalse => {
                    if inner == "0" {
                        positive_match = true;
                    }
                }
                Comparison::Contains => {
                    if inner.to_lowercase().contains(&needle) {
                        positive_match = true;
                    }
                }
                Comparison::DoesNotContain => {
                    if inner.to_lowercase().contains(&needle) {
                        negative_violation = true;
                    }
                }
                Comparison::IsEqualTo => {
                    if inner.to_lowercase() == needle {
                        positive_match = true;
                    }
                }
                Comparison::IsNotEqualTo => {
                    if inner.to_lowercase() == needle {
                        negative_violation = true;
                    }
                }
                Comparison::GreaterThan => {
                    if let (Ok(left), Ok(right)) =
                        (inner.trim().parse::<i32>(), value.trim().parse::<i32>())
                        && left > right
                    {
                        positive_match = true;
                    }
                }
                Comparison::LesserThan => {
                    if let (Ok(left), Ok(right)) =
                        (inner.trim().parse::<i32>(), value.trim().parse::<i32>())
                        && left < right
                    {
                        positive_match = true;
                    }
                }
            }
        }
        let matched = if comparison.is_negative() {
            !negative_violation
        } else {
            positive_match
        };
        if matched {
            hits.push(guid);
        }
    }
    Ok(hits)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xpath_subset_evaluates_wildcards_descendants_and_predicates() {
        let xml = "<AssetList><Assets>\
            <Asset><Template>Product</Template><Values><Standard><GUID>1</GUID></Standard>\
            <FactoryOutputs><Item><Product>101</Product></Item><Item><Product>102</Product></Item></FactoryOutputs>\
            <InputAmountUpgrade><Item><Product>55</Product></Item></InputAmountUpgrade>\
            <Building><AssociatedRegions>Moderate;Colony01</AssociatedRegions></Building></Values></Asset>\
            <Asset><Template>FactoryBuilding7</Template><Values><Standard><GUID>2</GUID></Standard>\
            <Building><AssociatedRegions>Moderate</AssociatedRegions></Building></Values></Asset>\
            </Assets></AssetList>";
        let document = Document::parse(xml).unwrap();
        let root = document.root_element().unwrap();
        let assets: Vec<NodeId> = document.descendants_named(root, "Asset").collect();
        assert_eq!(assets.len(), 2);
        let values = |node: NodeId, expr: &str| -> Vec<String> {
            select_nodes(&document, node, expr)
                .unwrap()
                .into_iter()
                .map(|n| inner_text(&document, n))
                .collect()
        };
        assert_eq!(
            values(assets[0], "Values//FactoryOutputs/*/Product"),
            vec!["101", "102"]
        );
        assert_eq!(
            values(assets[0], "Values//InputAmountUpgrade/Item//Product"),
            vec!["55"]
        );
        assert_eq!(values(assets[0], "Values//*/ItemSet"), Vec::<String>::new());
        // `../../Asset[./Template[contains(., 'FactoryBuilding')]]/Values/Building/AssociatedRegions`
        let region = values(
            assets[0],
            "Values//../../Asset[./Template[contains(., 'FactoryBuilding')]]/Values/Building/AssociatedRegions",
        );
        assert_eq!(region, vec!["Moderate"]);
        // `Asset[Template contains(., 'Ship')]` sugar form.
        let ship_xml = "<AssetList><Assets><Asset><Template>TradeShip</Template><Values><ItemContainer><StackLimit>5</StackLimit></ItemContainer></Values></Asset></Assets></AssetList>";
        let ship_doc = Document::parse(ship_xml).unwrap();
        let ship_root = ship_doc.root_element().unwrap();
        let ship_asset = ship_doc
            .descendants_named(ship_root, "Asset")
            .next()
            .unwrap();
        let limits: Vec<String> = select_nodes(
            &ship_doc,
            ship_asset,
            "Values//../../Asset[Template contains(., 'Ship')]/Values/ItemContainer/StackLimit",
        )
        .unwrap()
        .into_iter()
        .map(|n| inner_text(&ship_doc, n))
        .collect();
        assert_eq!(limits, vec!["5"]);
    }

    #[test]
    fn filter_search_matches_watchdog_semantics() {
        let xml = "<AssetList><Assets>\
            <Asset><Template>Product</Template><Values><Standard><GUID>10</GUID></Standard><StorageLevel>3</StorageLevel><IsAbstract>1</IsAbstract><Costs><Item><Ingredient>101</Ingredient></Item></Costs><Shipyard><ModuleLimitPercent>25</ModuleLimitPercent></Shipyard></Values></Asset>\
            <Asset><Template>Product</Template><Values><Standard><GUID>11</GUID></Standard><StorageLevel>5</StorageLevel><IsAbstract>0</IsAbstract><Costs><Item><Ingredient>202</Ingredient></Item></Costs></Values></Asset>\
            <Asset><Template>FactoryBuilding7</Template><Values><Standard><GUID>20</GUID></Standard><StorageLevel>3</StorageLevel></Values></Asset>\
            </Assets></AssetList>";
        let document = Document::parse(xml).unwrap();
        // `*` includes Products and FactoryBuilding7.
        assert_eq!(
                find_assets_by_xml(
                    &document,
                    "*",
                    "Values//StorageLevel",
                    "3",
                    "is equal to"
                )
                .unwrap(),
            vec!["10", "20"]
        );
        // `;Product` only Products; `greater than`.
        assert_eq!(
                find_assets_by_xml(
                    &document,
                    ";Product",
                    "Values//StorageLevel",
                    "3",
                    "greater than"
                )
                .unwrap(),
            vec!["11"]
        );
        assert_eq!(
                find_assets_by_xml(
                    &document,
                    ";Product",
                    "Values//StorageLevel",
                    "5",
                    "lesser than"
                )
                .unwrap(),
            vec!["10"]
        );
        // Boolean force "1"/"0" is done by the dialog; is true/is false match 1/0.
        assert_eq!(
                find_assets_by_xml(
                    &document,
                    ";Product",
                    "Values//IsAbstract",
                    "1",
                    "is true"
                )
                .unwrap(),
            vec!["10"]
        );
        assert_eq!(
                find_assets_by_xml(
                    &document,
                    ";Product",
                    "Values//IsAbstract",
                    "0",
                    "is false"
                )
                .unwrap(),
            vec!["11"]
        );
        // Contains / does not contain (negative matches assets without nodes).
        assert_eq!(
                find_assets_by_xml(
                    &document,
                    ";Product",
                    "Values//Costs/Item/Ingredient",
                    "10",
                    "contains"
                )
                .unwrap(),
            vec!["10"]
        );
        assert_eq!(
                find_assets_by_xml(
                    &document,
                    ";Product",
                    "Values//Shipyard/ModuleLimitPercent",
                    "25",
                    "does not contain"
                )
                .unwrap(),
            vec!["11"]
        );
        // Invalid comparison and invalid group are errors.
        assert!(
            find_assets_by_xml(
                &document,
                ";Product",
                "Values//StorageLevel",
                "3",
                "bogus"
            )
            .is_err()
        );
        assert!(
            find_assets_by_xml(
                &document,
                ";Nope",
                "Values//StorageLevel",
                "3",
                "is equal to"
            )
            .is_err()
        );
    }
}
