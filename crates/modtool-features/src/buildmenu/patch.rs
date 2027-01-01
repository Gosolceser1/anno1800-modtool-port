//! Applies the menu operations of a mod to the menu database (the original starts xmltest.exe, 60209).

use std::collections::HashSet;

use modtool_core::asset_xml::{Document, NodeId, NodeKind};
use modtool_mods::guid_list;
use serde::Serialize;

use super::*;

/// Outcome counters of [`apply_menu_modops`] and of the filtered patch step
/// used by [`update_build_menus_with_progress`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct PatchReport {
    /// ModOps considered (after the optional filter).
    pub ops_seen: usize,
    /// ModOps that changed the base document.
    pub ops_applied: usize,
    /// ModOps whose target node(s) did not exist in the base document.
    pub ops_skipped_no_match: usize,
    /// ModOps using an operation or Path this patcher does not implement.
    pub ops_skipped_unsupported: usize,
    /// Asset-defining operations among the applied ones.
    pub asset_ops_applied: usize,
    /// Path-targeted operations among the applied ones.
    pub path_ops_applied: usize,
    /// Human-readable diagnostics (capped at 64 entries).
    pub warnings: Vec<String>,
}

impl PatchReport {
    fn warn(&mut self, message: impl Into<String>) {
        if self.warnings.len() < 64 {
            self.warnings.push(message.into());
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum OpOutcome {
    Applied,
    NoMatch,
    Unsupported,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum SegmentPredicate {
    None,
    Position(usize),
    /// `Name=X`: a child element with this text.
    ChildEquals(String, String),
    /// `Building=X or (position()=N and (not(../Item[Building='X'])))`, the
    /// predicate emitted by `OUTPUTBUILDMENU` and the new-menu writers.
    Fallback {
        position: usize,
        building: String,
    },
}

pub(super) fn strip_quotes(value: &str) -> &str {
    let value = value.trim();
    if value.len() >= 2 {
        let bytes = value.as_bytes();
        let first = bytes[0];
        let last = bytes[value.len() - 1];
        if (first == b'\'' && last == b'\'') || (first == b'"' && last == b'"') {
            return value[1..value.len() - 1].trim();
        }
    }
    value
}

pub(super) fn strip_field<'a>(predicate: &'a str, field: &str) -> Option<&'a str> {
    let rest = predicate.trim().strip_prefix(field)?;
    let rest = rest.trim().strip_prefix('=')?;
    Some(strip_quotes(rest))
}

pub(super) fn parse_predicate(predicate: &str) -> Option<SegmentPredicate> {
    let predicate = predicate.trim();
    if predicate.is_empty() {
        return Some(SegmentPredicate::None);
    }
    if let Some((left, rest)) = predicate.split_once(" or (position()=") {
        let building = strip_field(left, "Building")?.to_owned();
        let (position_part, rest) = rest.split_once(" and (not(")?;
        let position: usize = position_part.trim().parse().ok()?;
        let index = rest.find("Building=")?;
        let value = rest[index + "Building=".len()..]
            .trim()
            .trim_end_matches([']', ')']);
        let value = strip_quotes(value);
        return Some(SegmentPredicate::Fallback {
            position,
            building: if value.is_empty() {
                building
            } else {
                value.to_owned()
            },
        });
    }
    if let Some((name, value)) = predicate.split_once('=') {
        let name = name.trim();
        if !name.is_empty() && name.chars().all(char::is_alphanumeric) {
            let value = strip_quotes(value).to_owned();
            return Some(SegmentPredicate::ChildEquals(name.to_owned(), value));
        }
    }
    if let Some(rest) = predicate.strip_prefix("position()=") {
        return rest
            .trim()
            .parse::<usize>()
            .ok()
            .map(SegmentPredicate::Position);
    }
    predicate
        .parse::<usize>()
        .ok()
        .map(SegmentPredicate::Position)
}

pub(super) fn parse_segment(segment: &str) -> Option<(String, SegmentPredicate)> {
    let segment = segment.trim();
    if segment.is_empty() {
        return None;
    }
    if let Some(open) = segment.find('[') {
        if !segment.ends_with(']') {
            return None;
        }
        let name = segment[..open].trim();
        if name.is_empty() {
            return None;
        }
        let predicate = parse_predicate(&segment[open + 1..segment.len() - 1])?;
        Some((name.to_owned(), predicate))
    } else {
        Some((segment.to_owned(), SegmentPredicate::None))
    }
}

/// Evaluate the XPath subset used by build-menu ModOps.
///
/// Supported: absolute or relative `/A/B/...` steps, exact child names (and
/// `*`), `[N]`, `[position()=N]`, `[Name=X]`, and the generated
/// `[Building=X or (position()=N and (not(../Item[Building='X'])))]`
/// predicate.  Returns `None` for unsupported syntax (including general
/// XPath expressions), `Some(vec![])` when the path is valid but matches
/// nothing.
pub(super) fn eval_path(doc: &Document, scope: NodeId, path: &str) -> Option<Vec<NodeId>> {
    let trimmed = path.trim();
    if trimmed.is_empty() || trimmed == "/" {
        return Some(vec![scope]);
    }
    let body = trimmed.strip_prefix('/').unwrap_or(trimmed);
    let mut current = vec![scope];
    // Predicates contain `../Item[...]` paths; only split on slashes outside
    // brackets so the fallback predicate stays in one segment.
    let mut segments: Vec<String> = Vec::new();
    let mut segment = String::new();
    let mut bracket_depth = 0i32;
    for ch in body.chars() {
        match ch {
            '[' => {
                bracket_depth += 1;
                segment.push(ch);
            }
            ']' => {
                bracket_depth -= 1;
                segment.push(ch);
            }
            '/' if bracket_depth == 0 => {
                segments.push(std::mem::take(&mut segment));
            }
            _ => segment.push(ch),
        }
    }
    segments.push(segment);
    if bracket_depth != 0 {
        return None;
    }
    for raw_segment in segments {
        let segment = raw_segment.trim();
        if segment.is_empty() {
            return None;
        }
        let (name, predicate) = parse_segment(segment)?;
        let mut next = Vec::new();
        for node in current {
            if doc.node_kind(node) != Some(NodeKind::Element) {
                continue;
            }
            let candidates: Vec<NodeId> = if name == "*" {
                element_children(doc, node)
            } else {
                child_elements_named(doc, node, &name)
            };
            match &predicate {
                SegmentPredicate::None => next.extend(candidates),
                SegmentPredicate::Position(position) => {
                    if *position >= 1 && *position <= candidates.len() {
                        next.push(candidates[*position - 1]);
                    }
                }
                SegmentPredicate::ChildEquals(name, value) => {
                    next.extend(candidates.into_iter().filter(|candidate| {
                        child_text(doc, *candidate, name).as_deref() == Some(value.as_str())
                    }));
                }
                SegmentPredicate::Fallback { position, building } => {
                    let matching: Vec<NodeId> = candidates
                        .iter()
                        .copied()
                        .filter(|candidate| {
                            child_text(doc, *candidate, "Building").as_deref()
                                == Some(building.as_str())
                        })
                        .collect();
                    if !matching.is_empty() {
                        next.extend(matching);
                    } else if *position >= 1 && *position <= candidates.len() {
                        next.push(candidates[*position - 1]);
                    }
                }
            }
        }
        current = next;
        if current.is_empty() {
            break;
        }
    }
    Some(current)
}

pub(super) fn apply_asset_modop(
    base: &mut Document,
    patch: &Document,
    op_type: &str,
    guid_attr: &str,
    asset_elems: &[NodeId],
    report: &mut PatchReport,
) -> OpOutcome {
    match op_type {
        "replace" => {
            let targets: Vec<NodeId> = if guid_attr.is_empty() {
                let embedded = asset_elems
                    .first()
                    .and_then(|asset| asset_standard_guid(patch, *asset))
                    .unwrap_or_default();
                find_assets(base, &embedded)
            } else {
                let mut found = Vec::new();
                for target_guid in guid_list(guid_attr) {
                    found.extend(find_assets(base, target_guid));
                }
                found
            };
            if targets.is_empty() {
                return OpOutcome::NoMatch;
            }
            let mut applied = false;
            for target in targets {
                let Some(parent) = base.parent(target) else {
                    continue;
                };
                let mut anchor = None;
                for (index, asset) in asset_elems.iter().enumerate() {
                    let Ok(imported) = import_subtree(patch, *asset, base) else {
                        continue;
                    };
                    if index == 0 {
                        if base.insert_before(parent, target, imported).is_ok() {
                            anchor = Some(imported);
                        } else {
                            let _ = base.remove(imported);
                        }
                    } else if let Some(previous) = anchor {
                        let _ = base.insert_after(parent, previous, imported);
                    }
                }
                if anchor.is_some() && base.remove(target).is_ok() {
                    applied = true;
                }
            }
            if applied {
                OpOutcome::Applied
            } else {
                OpOutcome::NoMatch
            }
        }
        "addnextsibling" | "addprevsibling" => {
            if guid_attr.is_empty() {
                report.warn(format!(
                    "ModOp Type={op_type} has no GUID attribute; only asset-anchored sibling adds are supported"
                ));
                return OpOutcome::Unsupported;
            }
            let mut anchors = Vec::new();
            for guid in guid_list(guid_attr) {
                anchors.extend(find_assets(base, guid));
            }
            if anchors.is_empty() {
                return OpOutcome::NoMatch;
            }
            let mut applied = false;
            for anchor in anchors {
                let Some(parent) = base.parent(anchor) else {
                    continue;
                };
                let mut position = anchor;
                for asset in asset_elems {
                    let Ok(imported) = import_subtree(patch, *asset, base) else {
                        continue;
                    };
                    let result = if op_type == "addnextsibling" {
                        base.insert_after(parent, position, imported)
                    } else {
                        base.insert_before(parent, anchor, imported)
                    };
                    if result.is_ok() {
                        applied = true;
                        if op_type == "addnextsibling" {
                            position = imported;
                        }
                    } else {
                        let _ = base.remove(imported);
                    }
                }
            }
            if applied {
                OpOutcome::Applied
            } else {
                OpOutcome::NoMatch
            }
        }
        other => {
            report.warn(format!(
                "asset ModOp Type={other:?} is not supported by the menu patcher"
            ));
            OpOutcome::Unsupported
        }
    }
}

pub(super) fn replace_targets(
    base: &mut Document,
    patch: &Document,
    targets: &[NodeId],
    content: &[NodeId],
    base_root: NodeId,
) -> bool {
    let mut applied = false;
    for target in targets {
        if *target == base_root {
            continue;
        }
        let Some(parent) = base.parent(*target) else {
            continue;
        };
        if content.is_empty() {
            if base.remove(*target).is_ok() {
                applied = true;
            }
            continue;
        }
        let mut anchor = None;
        for (index, node) in content.iter().enumerate() {
            let Ok(imported) = import_subtree(patch, *node, base) else {
                continue;
            };
            if index == 0 {
                if base.insert_before(parent, *target, imported).is_ok() {
                    anchor = Some(imported);
                } else {
                    let _ = base.remove(imported);
                }
            } else if let Some(previous) = anchor {
                let _ = base.insert_after(parent, previous, imported);
            }
        }
        if anchor.is_some() && base.remove(*target).is_ok() {
            applied = true;
        }
    }
    applied
}

pub(super) fn apply_path_modop(
    base: &mut Document,
    patch: &Document,
    op_type: &str,
    guid_attr: &str,
    path_attr: Option<&str>,
    content: &[NodeId],
    report: &mut PatchReport,
) -> OpOutcome {
    let Some(base_root) = base.root_element() else {
        return OpOutcome::NoMatch;
    };
    let scope: Vec<NodeId> = if guid_attr.is_empty() {
        vec![base_root]
    } else {
        let mut nodes = Vec::new();
        for guid in guid_list(guid_attr) {
            nodes.extend(find_assets(base, guid));
        }
        if nodes.is_empty() {
            return OpOutcome::NoMatch;
        }
        nodes
    };
    let path = path_attr.unwrap_or("/");
    match op_type {
        "addnextsibling" | "addprevsibling" => {
            let mut applied = false;
            for scope_node in scope {
                let Some(targets) = eval_path(base, scope_node, path) else {
                    report.warn(format!("unsupported Path {path:?} in ModOp Type={op_type}"));
                    return OpOutcome::Unsupported;
                };
                for target in targets {
                    let Some(parent) = base.parent(target) else {
                        continue;
                    };
                    let mut position = target;
                    for node in content {
                        let Ok(imported) = import_subtree(patch, *node, base) else {
                            continue;
                        };
                        let result = if op_type == "addnextsibling" {
                            base.insert_after(parent, position, imported)
                        } else {
                            base.insert_before(parent, target, imported)
                        };
                        if result.is_ok() {
                            applied = true;
                            if op_type == "addnextsibling" {
                                position = imported;
                            }
                        } else {
                            let _ = base.remove(imported);
                        }
                    }
                }
            }
            if applied {
                OpOutcome::Applied
            } else {
                OpOutcome::NoMatch
            }
        }
        "add" => {
            let mut applied = false;
            for scope_node in scope {
                let targets = if path_attr.is_none() || path == "/" {
                    vec![scope_node]
                } else {
                    match eval_path(base, scope_node, path) {
                        Some(targets) => targets,
                        None => {
                            report.warn(format!("unsupported Path {path:?} in ModOp Type=add"));
                            return OpOutcome::Unsupported;
                        }
                    }
                };
                for target in targets {
                    if base.node_kind(target) != Some(NodeKind::Element) {
                        continue;
                    }
                    for node in content {
                        let Ok(imported) = import_subtree(patch, *node, base) else {
                            continue;
                        };
                        if base.append_child(target, imported).is_ok() {
                            applied = true;
                        } else {
                            let _ = base.remove(imported);
                        }
                    }
                }
            }
            if applied {
                OpOutcome::Applied
            } else {
                OpOutcome::NoMatch
            }
        }
        "remove" => {
            let mut targets = Vec::new();
            if path_attr.is_none() || path == "/" {
                targets = scope;
            } else {
                for scope_node in scope {
                    match eval_path(base, scope_node, path) {
                        Some(found) => targets.extend(found),
                        None => {
                            report.warn(format!("unsupported Path {path:?} in ModOp Type=remove"));
                            return OpOutcome::Unsupported;
                        }
                    }
                }
            }
            let mut removed = 0usize;
            for target in targets {
                if target == base_root {
                    continue;
                }
                if base.remove(target).is_ok() {
                    removed += 1;
                }
            }
            if removed > 0 {
                OpOutcome::Applied
            } else {
                OpOutcome::NoMatch
            }
        }
        "replace" => {
            let mut targets = Vec::new();
            if path_attr.is_none() || path == "/" {
                targets = scope;
            } else {
                for scope_node in scope {
                    match eval_path(base, scope_node, path) {
                        Some(found) => targets.extend(found),
                        None => {
                            report.warn(format!("unsupported Path {path:?} in ModOp Type=replace"));
                            return OpOutcome::Unsupported;
                        }
                    }
                }
            }
            if targets.is_empty() {
                return OpOutcome::NoMatch;
            }
            if replace_targets(base, patch, &targets, content, base_root) {
                OpOutcome::Applied
            } else {
                OpOutcome::NoMatch
            }
        }
        "merge" => {
            report.warn("ModOp Type=merge is not supported by the menu patcher");
            OpOutcome::Unsupported
        }
        other => {
            report.warn(format!("unknown ModOp Type={other:?} ignored"));
            OpOutcome::Unsupported
        }
    }
}

pub(super) fn apply_modops_filtered<F>(
    base: &mut Document,
    patch: &Document,
    filter: Option<&F>,
) -> PatchReport
where
    F: Fn(&Document, NodeId) -> bool,
{
    let mut report = PatchReport::default();
    let Some(patch_root) = patch.root_element() else {
        report.warn("patch document has no root element");
        return report;
    };
    if patch.name(patch_root) != Some("ModOps") {
        report.warn(format!(
            "patch document root is <{}>, expected <ModOps>",
            patch.name(patch_root).unwrap_or("?")
        ));
        return report;
    }
    let Some(base_root) = base.root_element() else {
        report.warn("base document has no root element");
        return report;
    };
    if base.name(base_root) != Some("ModOps") {
        report.warn(format!(
            "base document root is <{}>, expected <ModOps>",
            base.name(base_root).unwrap_or("?")
        ));
        return report;
    }
    for modop in element_children(patch, patch_root) {
        if patch.name(modop) != Some("ModOp") {
            continue;
        }
        if let Some(filter) = filter
            && !filter(patch, modop)
        {
            continue;
        }
        report.ops_seen += 1;
        let op_type = patch
            .attr(modop, "Type")
            .map(|value| value.trim().to_ascii_lowercase())
            .unwrap_or_default();
        let guid_attr = patch
            .attr(modop, "GUID")
            .map(|value| value.trim().to_owned())
            .unwrap_or_default();
        let path_attr = patch
            .attr(modop, "Path")
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty());
        let content = element_children(patch, modop);
        let asset_elems: Vec<NodeId> = content
            .iter()
            .copied()
            .filter(|node| patch.name(*node) == Some("Asset"))
            .collect();
        let (outcome, is_asset_op) = if !asset_elems.is_empty() {
            (
                apply_asset_modop(base, patch, &op_type, &guid_attr, &asset_elems, &mut report),
                true,
            )
        } else {
            (
                apply_path_modop(
                    base,
                    patch,
                    &op_type,
                    &guid_attr,
                    path_attr.as_deref(),
                    &content,
                    &mut report,
                ),
                false,
            )
        };
        match outcome {
            OpOutcome::Applied => {
                report.ops_applied += 1;
                if is_asset_op {
                    report.asset_ops_applied += 1;
                } else {
                    report.path_ops_applied += 1;
                }
            }
            OpOutcome::NoMatch => report.ops_skipped_no_match += 1,
            OpOutcome::Unsupported => report.ops_skipped_unsupported += 1,
        }
    }
    report
}

/// Apply the menu-relevant subset of a `<ModOps>` patch document to a
/// `<ModOps>` base document, in place.
///
/// This is the in-process replacement for `XMLPATCH` (60209–60218, which ran
/// the native `xmltest.exe`) as used by `UPDATEBUILDMENUS`.  Supported
/// operations:
///
/// * asset operations (`Type="replace"` / `addNextSibling` / `addPrevSibling`
///   with an `<Asset>` child): exact-GUID lookup of the target asset,
///   whole-asset replacement or sibling insertion (new assets anchored at
///   `112790` become additional `<Asset>` children of the anchor's `ModOp`,
///   matching the shipped merged `BuildMenus.xml`);
/// * path operations (`addNextSibling`, `addPrevSibling`, `add`, `remove`,
///   `replace`) on an asset identified by `GUID`, or on the document root when
///   `GUID` is absent, using the supported XPath subset described above
///   (exact child names, `[N]`/`[position()=N]`, `[Building=X]` and the
///   generated fallback predicate).
///
/// Every operation is independent; a failure is counted and never aborts the
/// remaining operations.  Unsupported operations (for example `merge`, or a
/// general XPath expression) are reported in [`PatchReport::warnings`].
pub fn apply_menu_modops(base: &mut Document, patch: &Document) -> PatchReport {
    apply_modops_filtered::<fn(&Document, NodeId) -> bool>(base, patch, None)
}

pub(super) fn modop_has_guid_path(doc: &Document, modop: NodeId, marker: &str) -> bool {
    doc.attr(modop, "GUID").is_some()
        && doc
            .attr(modop, "Path")
            .is_some_and(|path| path.contains(marker))
}

pub(super) fn modop_has_template(doc: &Document, modop: NodeId, template: &str) -> bool {
    child_elements_named(doc, modop, "Asset")
        .iter()
        .any(|asset| child_text(doc, *asset, "Template").as_deref() == Some(template))
}

pub(super) fn has_construction_menu_ops(doc: &Document) -> bool {
    doc.descendants_named(doc.root(), "ModOp")
        .any(|modop| modop_has_guid_path(doc, modop, "ConstructionCategory"))
}

pub(super) fn has_population_ops(doc: &Document) -> bool {
    doc.descendants_named(doc.root(), "ModOp").any(|modop| {
        modop_has_guid_path(doc, modop, "PopulationInputs")
            || modop_has_template(doc, modop, "PopulationLevel7")
    })
}

pub(super) fn collect_asset_guids(doc: &Document) -> HashSet<String> {
    doc.descendants_named(doc.root(), "Asset")
        .filter_map(|asset| asset_standard_guid(doc, asset))
        .filter(|guid| !guid.is_empty())
        .collect()
}

pub(super) fn menu_patch_relevant(
    mod_doc: &Document,
    modop: NodeId,
    base_guids: &HashSet<String>,
) -> bool {
    if modop_has_guid_path(mod_doc, modop, "ConstructionCategory") {
        return true;
    }
    let op_guid_matches = mod_doc.attr(modop, "GUID").is_some_and(|value| {
        guid_list(&value)
            .iter()
            .any(|guid| base_guids.contains(*guid))
    });
    if op_guid_matches {
        return true;
    }
    child_elements_named(mod_doc, modop, "Asset")
        .into_iter()
        .any(|asset| {
            matches!(
                child_text(mod_doc, asset, "Template").as_deref(),
                Some("ConstructionCategory" | "ProductionChain")
            ) || asset_standard_guid(mod_doc, asset).is_some_and(|guid| base_guids.contains(&guid))
        })
}

pub(super) fn population_patch_relevant(
    mod_doc: &Document,
    modop: NodeId,
    base_guids: &HashSet<String>,
) -> bool {
    if modop_has_guid_path(mod_doc, modop, "PopulationInputs") {
        return true;
    }
    if mod_doc.attr(modop, "GUID").is_some_and(|value| {
        guid_list(&value)
            .iter()
            .any(|guid| base_guids.contains(*guid))
    }) {
        return true;
    }
    child_elements_named(mod_doc, modop, "Asset")
        .into_iter()
        .any(|asset| {
            child_text(mod_doc, asset, "Template").as_deref() == Some("PopulationLevel7")
                || asset_standard_guid(mod_doc, asset)
                    .is_some_and(|guid| base_guids.contains(&guid))
        })
}

pub(super) fn trim_modops_close_bytes(bytes: &[u8]) -> Vec<u8> {
    const CLOSE: &[u8] = b"</ModOps>";
    if let Some(position) = bytes
        .windows(CLOSE.len())
        .position(|window| window == CLOSE)
    {
        let end = position + CLOSE.len();
        let line_end = bytes[end..]
            .iter()
            .position(|byte| *byte == b'\n')
            .map(|offset| end + offset + 1)
            .unwrap_or(bytes.len());
        return bytes[..line_end].to_vec();
    }
    bytes.to_vec()
}
