//! "`FixFile` and `findAllNodes`: values of the base object."

use super::*;

/// Paths of all leaf text nodes of the asset, using sibling positions
/// (`Name`, `Name[2]`, ...) and `/` separators (port of `findAllNodes`, lines
/// 792-823).
///
/// Original C# defect fixed: the C# recursion re-selected *all* same-name
/// siblings on every call, so a group of N same-name elements emitted every
/// child path N times (and [`fix_file`] repeated replacements). This walker
/// visits each node once and emits each legitimate indexed path exactly once;
/// the same `Name`/`Name[2]` indexing is retained, so a sibling group whose
/// earlier member has no text leaves still emits the correct indexed paths for
/// its later members. Whitespace-only text nodes are ignored because the C#
/// DOM stripped them on load.
pub fn find_all_nodes(document: &Document, asset: NodeId) -> Vec<String> {
    let mut paths = Vec::new();
    collect_all_nodes(document, asset, "", &mut paths);
    paths
}

fn collect_all_nodes(document: &Document, node: NodeId, prefix: &str, paths: &mut Vec<String>) {
    let Some(name) = document.name(node) else {
        return;
    };
    let Some(parent) = document.parent(node) else {
        return;
    };
    // Position among same-name element siblings (1-based), as C# computed by
    // counting `ParentNode.SelectNodes(node.Name)`. Walking one node at a time
    // (instead of C#'s re-selection loop) keeps every path unique.
    let position = document
        .children(parent)
        .filter(|&child| document.name(child) == Some(name))
        .position(|child| child == node)
        .map(|index| index + 1)
        .unwrap_or(1);
    let path = if position > 1 {
        format!("{prefix}{name}[{position}]")
    } else {
        format!("{prefix}{name}")
    };
    let child_prefix = format!("{path}/");
    let mut emitted_for_this_node = false;
    for child in document.children(node) {
        match document.node_kind(child) {
            Some(NodeKind::Text) => {
                let text = document.text_content(child).unwrap_or_default();
                // An element with several direct text nodes still contributes
                // one path (C# emitted the same path once per text node).
                if !is_insignificant_whitespace(&text) && !emitted_for_this_node {
                    paths.push(path.clone());
                    emitted_for_this_node = true;
                }
            }
            Some(NodeKind::Element) => {
                collect_all_nodes(document, child, &child_prefix, paths);
            }
            // C# only treats `#text` specially; comments, CDATA and PIs never
            // yield leaf paths.
            _ => {}
        }
    }
}

/// Port of `FixFile` (lines 477-581), without the final save.
///
/// `base` is the document to modify (the rebuilt template asset or the base
/// asset); `fix` is the extracted/derived asset whose scalar leaf text values
/// are copied. The steps are:
/// 1. unique [`find_all_nodes`] paths on the first `//Asset` of `fix`;
/// 2. for each path (skipping empty and anything containing `BaseAssetGUID`)
///    create the missing base chain (materializing indexed siblings up to the
///    requested ordinal), then replace the leaf with a fresh element holding
///    the fix document's `InnerText` (attributes are not copied, same as C#;
///    audited: the live inputs contain no attributes or mixed-content leaves);
/// 3. remove every `<VectorElement>` child of every `<Item>`;
/// 4. set `<ModOp GUID>` to the base's direct `Asset/Values/Standard/GUID`
///    (C# used the global first `//Standard/GUID`, which a nested `Standard`
///    could shadow).
///
/// Missing paths and malformed selections are skipped with warnings instead
/// of throwing, following C#'s `try/catch` regions.
pub fn fix_file(base: &mut Document, fix: &Document) -> Result<FixFileReport, XmlError> {
    let mut report = FixFileReport::default();
    let Some(fix_root) = fix.root_element() else {
        report
            .warnings
            .push("fix document has no root element; nothing merged".to_owned());
        return Ok(report);
    };
    if base.root_element().is_none() {
        report
            .warnings
            .push("base document has no root element; nothing merged".to_owned());
        return Ok(report);
    }
    // C#: documentElement2.SelectSingleNode("//Asset").
    let Some(fix_asset) = find_path_from_root(fix, fix_root, &["Asset"]) else {
        report
            .warnings
            .push("fix document has no //Asset; nothing merged".to_owned());
        return Ok(report);
    };
    // C#: documentElement2.SelectSingleNode("//ModOps/ModOp") and the same on
    // the base document.
    let Some(fix_modop) = find_path_anywhere(fix, &["ModOps", "ModOp"]) else {
        report
            .warnings
            .push("fix document has no //ModOps/ModOp; nothing merged".to_owned());
        return Ok(report);
    };
    let Some(base_modop) = find_path_anywhere(base, &["ModOps", "ModOp"]) else {
        report
            .warnings
            .push("base document has no //ModOps/ModOp; nothing merged".to_owned());
        return Ok(report);
    };

    let paths = find_all_nodes(fix, fix_asset);
    report.paths = paths.len();
    for path in &paths {
        // C# line 491: skip empty paths and anything containing BaseAssetGUID
        // (the derived asset's base reference must not be copied).
        if path.is_empty() || path.contains("BaseAssetGUID") {
            report.paths_skipped += 1;
            continue;
        }
        let segments = parse_path_segments(path);
        if segments.len() < 2 {
            report.paths_skipped += 1;
            continue;
        }
        let Some(fix_leaf) = eval_relative(fix, fix_modop, &segments) else {
            report.paths_skipped += 1;
            continue;
        };
        // The C# code reads xmlNode3.Name / InnerText, so a non-element would
        // fail and be swallowed; skip those here.
        if fix.node_kind(fix_leaf) != Some(NodeKind::Element) {
            report.paths_skipped += 1;
            continue;
        }

        // C# lines 496-537: if the base lacks the full path, create the
        // missing chain. Fixed: indexed segments (`Item[3]`) materialize
        // siblings up to the requested ordinal instead of only one element;
        // C# selected `[last()]` and could lose values behind an earlier
        // sibling that had no text leaves.
        if eval_relative(base, base_modop, &segments).is_none() {
            match ensure_relative_path(base, base_modop, &segments)? {
                Some(_) => report.paths_created += 1,
                None => {
                    // An out-of-range/invalid predicate (e.g. `[0]`, which the
                    // port never emits) cannot be materialized; skip cleanly.
                    report.paths_skipped += 1;
                    continue;
                }
            }
        }

        // C# lines 540-568: walk to the parent, replace the first direct
        // child with the leaf's name (ReplaceChild throws when it is absent;
        // caught and ignored).
        let leaf_name = fix.name(fix_leaf).unwrap_or_default().to_owned();
        let parent_segments = &segments[..segments.len() - 1];
        let Some(parent) = eval_relative(base, base_modop, parent_segments) else {
            report.paths_skipped += 1;
            continue;
        };
        let Some(old_child) = base.children_named(parent, &leaf_name).next() else {
            report.paths_skipped += 1;
            continue;
        };
        let new_child = base.new_element(&leaf_name)?;
        let value = csharp_inner_text(fix, fix_leaf);
        base.set_text_content(new_child, &value)?;
        base.insert_before(parent, old_child, new_child)?;
        base.remove(old_child)?;
        report.replacements += 1;
    }

    // C# lines 570-574: foreach (item in //Item/VectorElement) remove item.
    // Collect first so detached-nested cases behave like the C# snapshot.
    let items: Vec<NodeId> = element_ids(base)
        .filter(|&node| base.name(node) == Some("Item"))
        .collect();
    for item in items {
        let vectors: Vec<NodeId> = base.children_named(item, "VectorElement").collect();
        for vector in vectors {
            base.remove(vector)?;
            report.vector_elements_removed += 1;
        }
    }

    // C# lines 575-579: ModOp GUID := //Standard/GUID (first in document).
    // Fixed: read the direct Asset/Values/Standard/GUID path so a nested
    // Standard element cannot shadow the asset's own Standard.
    match follow_direct(base, base_modop, &["Asset", "Values", "Standard", "GUID"]) {
        Some(guid_node) => {
            let guid = csharp_inner_text(base, guid_node);
            base.set_attr(base_modop, "GUID", &guid)?;
            report.guid_attribute_updated = true;
        }
        None => report.warnings.push(
            "base document has no Asset/Values/Standard/GUID; ModOp GUID attribute left unchanged"
                .to_owned(),
        ),
    }
    Ok(report)
}

/// `<GUID>` descendants first, then a direct-child path, relative to `from`.
#[derive(Debug, Clone)]
struct PathSegment {
    name: String,
    /// `[n]` (1-based) or `None` for the first child.
    index: Option<usize>,
}

fn parse_path_segments(path: &str) -> Vec<PathSegment> {
    path.split('/')
        .filter(|segment| !segment.is_empty())
        .map(|segment| {
            if let (Some(open), Some(close)) = (segment.find('['), segment.rfind(']'))
                && close > open
            {
                let name = &segment[..open];
                let index = segment[open + 1..close].trim().parse::<usize>().ok();
                if !name.is_empty() {
                    return PathSegment {
                        name: name.to_owned(),
                        index,
                    };
                }
            }
            PathSegment {
                name: segment.to_owned(),
                index: None,
            }
        })
        .collect()
}

fn find_child_segment(
    document: &Document,
    parent: NodeId,
    segment: &PathSegment,
) -> Option<NodeId> {
    let mut matches = document.children_named(parent, &segment.name);
    match segment.index {
        Some(index) if index >= 1 => matches.nth(index - 1),
        Some(_) => None,
        None => matches.next(),
    }
}

/// Evaluate a `findAllNodes` path relative to `from` (`SelectSingleNode`).
fn eval_relative(document: &Document, from: NodeId, segments: &[PathSegment]) -> Option<NodeId> {
    let mut current = from;
    for segment in segments {
        current = find_child_segment(document, current, segment)?;
    }
    Some(current)
}

/// C# lines 498-536: create missing path segments.
///
/// Fixed C# defect: for an indexed segment `Name[n]` the C# code created a
/// single element and selected `Name[last()]`, so a missing `Item[3]` became
/// the second (or only) Item and the following parent lookup failed. This
/// implementation creates siblings until the requested ordinal exists and
/// selects that exact sibling. `None` keeps the original "first missing child"
/// behavior. Returns `Ok(None)` for an invalid ordinal such as `[0]`.
fn ensure_relative_path(
    document: &mut Document,
    from: NodeId,
    segments: &[PathSegment],
) -> Result<Option<NodeId>, XmlError> {
    let mut current = from;
    for segment in segments {
        if let Some(existing) = find_child_segment(document, current, segment) {
            current = existing;
            continue;
        }
        match segment.index {
            Some(position) if position >= 1 => {
                let mut existing = document.children_named(current, &segment.name).count();
                while existing < position {
                    let created = document.new_element(&segment.name)?;
                    document.append_child(current, created)?;
                    existing += 1;
                }
                let Some(selected) = document
                    .children_named(current, &segment.name)
                    .nth(position - 1)
                else {
                    return Ok(None);
                };
                current = selected;
            }
            Some(_) => return Ok(None),
            None => {
                let created = document.new_element(&segment.name)?;
                document.append_child(current, created)?;
                current = created;
            }
        }
    }
    Ok(Some(current))
}
