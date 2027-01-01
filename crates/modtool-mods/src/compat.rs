//! Anno 1800 ModOps compatibility lint for the updated Anno Mod Loader.
//!
//! Source: <https://jakobharder.github.io/anno-mod-loader/modops/> (overview,
//! basics, control, lists, content, xpath; read 2026-12-28).
//!
//! Anno 1800 supports the legacy `Type="…" Path="…"` form for `ModOp`,
//! `GUID`/`Template` lookup helpers, `Group`/`Include`/`Condition`/`AllowNoMatch`/
//! `Skip`, `Content`/`ModOpContent` (with node-set paths) and `#modid`
//! conditions. The following documented features are **Anno 117/2070 only**
//! and are flagged here because ModTool targets Anno 1800:
//!
//! * short-form operations (`<ModOp Replace="Standard/Name">`, `Add=`, `Merge=`,
//!   `Remove=`, `Append=`, `Prepend=`), the `Property=` lookup and
//!   `MaxRepeat` loop conditions;
//! * `<ModValue>`, `<ModItem>`, `<ModValueContent>` and `SkipParent` dynamic
//!   content helpers;
//! * dropping `<Asset>` elements directly under `<ModOps>` without a `ModOp`
//!   wrapper.
//!
//! Legacy `Replace`/`add`/`merge`/`addNextSibling`/`addPrevSibling`/`remove`
//! ModOps — exactly what the ModTool 5.5 port generates — pass cleanly.
//!
//! Severity mapping: the 117/2070-only features are `Error` in this port's
//! Anno 1800 lint; `unknown_type`, `missing_path` and `missing_type` follow
//! the 2026 `annomod check` "invalid ModOp → Warning" rule.

use modtool_core::asset_xml::{Document, NodeId};

use crate::modops::ModOpsDocument;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompatSeverity {
    /// Not supported by the Anno 1800 loader (documented as 117/2070 only) or
    /// structurally invalid for 1800.
    Error,
    /// Suspicious / probably unintended for 1800.
    Warning,
}

/// One Anno 1800 compatibility finding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompatFinding {
    pub severity: CompatSeverity,
    /// Stable machine-readable code (e.g. `short_op_1800`).
    pub code: &'static str,
    /// Location hint, e.g. `ModOp #2` or `ModOps/Asset #1`.
    pub location: String,
    pub message: String,
}

impl CompatFinding {
    fn new(
        severity: CompatSeverity,
        code: &'static str,
        location: impl Into<String>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            severity,
            code,
            location: location.into(),
            message: message.into(),
        }
    }
}

const SHORT_OP_ATTRS: [&str; 6] = ["Replace", "Add", "Merge", "Remove", "Append", "Prepend"];
const VALID_1800_TYPES: [&str; 6] = [
    "replace",
    "add",
    "merge",
    "addnextsibling",
    "addprevsibling",
    "remove",
];

/// Lint a parsed ModOps document against the documented Anno 1800 subset.
pub fn check_anno_1800(modops: &ModOpsDocument) -> Vec<CompatFinding> {
    let document = modops.document();
    let mut findings = Vec::new();
    let Some(root) = document.root_element() else {
        return findings;
    };
    if document.name(root) != Some("ModOps") {
        return findings;
    }
    let mut modop_index = 0usize;
    let mut asset_index = 0usize;
    for child in document.child_elements(root) {
        match document.name(child) {
            Some("ModOp") => {
                modop_index += 1;
                check_modop(
                    document,
                    child,
                    &format!("ModOp #{modop_index}"),
                    &mut findings,
                );
            }
            Some("Group") => {
                check_control_attrs(document, child, "Group #?", &mut findings);
                check_dynamic_content(document, child, &mut findings);
            }
            Some("Include") => check_control_attrs(document, child, "Include", &mut findings),
            Some("Asset") => {
                asset_index += 1;
                findings.push(CompatFinding::new(
                    CompatSeverity::Error,
                    "asset_without_modop",
                    format!("Asset #{asset_index}"),
                    format!(
                        "a bare <Asset> directly under <ModOps> is documented for Anno 117; wrap it in a <ModOp Type=\"{}\" GUID=\"…\"> for Anno 1800",
                        modtool_core::modop_type::ADD_NEXT_SIBLING
                    ),
                ));
            }
            _ => {}
        }
    }
    findings
}

fn check_control_attrs(
    document: &Document,
    node: NodeId,
    location: &str,
    findings: &mut Vec<CompatFinding>,
) {
    for attr in SHORT_OP_ATTRS {
        if document.attr(node, attr).is_some() {
            findings.push(CompatFinding::new(
                CompatSeverity::Error,
                "short_op_1800",
                location,
                format!(
                    "short-form attribute {attr}= is only supported in Anno 117/2070; use Type=\"…\" Path=\"…\" for Anno 1800"
                ),
            ));
        }
    }
    if document.attr(node, "Property").is_some() {
        findings.push(CompatFinding::new(
            CompatSeverity::Error,
            "property_lookup_1800",
            location,
            "the Property= lookup helper is only supported in Anno 117/2070",
        ));
    }
    if document.attr(node, "MaxRepeat").is_some() {
        findings.push(CompatFinding::new(
            CompatSeverity::Error,
            "maxrepeat_1800",
            location,
            "loop conditions with MaxRepeat are only supported in Anno 117/2070",
        ));
    }
}

fn check_modop(
    document: &Document,
    node: NodeId,
    location: &str,
    findings: &mut Vec<CompatFinding>,
) {
    check_control_attrs(document, node, location, findings);
    let type_value = document
        .attr(node, "Type")
        .map(|value| value.trim().to_owned());
    let has_short = SHORT_OP_ATTRS
        .iter()
        .any(|attr| document.attr(node, attr).is_some());
    match &type_value {
        Some(value) if !value.is_empty() => {
            if !VALID_1800_TYPES.contains(&value.to_ascii_lowercase().as_str()) {
                findings.push(CompatFinding::new(
                    CompatSeverity::Warning,
                    "unknown_type",
                    location,
                    format!(
                        "unknown ModOp Type {value:?}; documented Anno 1800 types are Replace, add, merge, addNextSibling, addPrevSibling and remove"
                    ),
                ));
            }
            let path = document.attr(node, "Path").unwrap_or_default();
            let guid = document.attr(node, "GUID").unwrap_or_default();
            if path.trim().is_empty() && guid.trim().is_empty() {
                findings.push(CompatFinding::new(
                    CompatSeverity::Warning,
                    "missing_path",
                    location,
                    "legacy ModOp has neither Path nor GUID; it will not match anything",
                ));
            }
        }
        _ if !has_short => {
            // 2026 `annomod check` rules: invalid ModOp → Warning
            // (`modop-type` in check_xml.cc).
            findings.push(CompatFinding::new(
                CompatSeverity::Warning,
                "missing_type",
                location,
                "ModOp has no Type attribute (and no Anno 117 short-form operation)",
            ));
        }
        _ => {}
    }
    check_dynamic_content(document, node, findings);
}

fn check_dynamic_content(document: &Document, node: NodeId, findings: &mut Vec<CompatFinding>) {
    for descendant in document.descendants(node) {
        let Some(name) = document.name(descendant) else {
            continue;
        };
        let (code, message) = match name {
            "ModValue" => (
                "modvalue_1800",
                "<ModValue> dynamic content is only supported in Anno 117/2070; use Content=/<ModOpContent> for Anno 1800",
            ),
            "ModValueContent" => (
                "modvaluecontent_1800",
                "<ModValueContent> is only supported in Anno 117/2070; use <ModOpContent> for Anno 1800",
            ),
            "ModItem" => (
                "moditem_1800",
                "<ModItem> list merging is only supported in Anno 117/2070; use Condition + addNextSibling/merge for Anno 1800",
            ),
            _ => continue,
        };
        if findings.iter().any(|finding| finding.code == code) {
            continue;
        }
        findings.push(CompatFinding::new(
            CompatSeverity::Error,
            code,
            format!("<{name}>"),
            message,
        ));
    }
}
