//! `modtool mods check`: validate an Anno 1800 mod folder like the `annomod
//! check` command of the updated Anno Mod Loader
//! (<https://jakobharder.github.io/anno-mod-loader/annomod/#check-mods>,
//! audited 2026-12-29; see `_research/validation/modinfo_guidranges.md`).
//!
//! The 2026 check rules and how this offline port maps them:
//!
//! | 2026 rule | Result | Here |
//! |---|---|---|
//! | Missing or invalid `modinfo.json(c)` | Error | `modinfo_invalid` |
//! | Literal asset GUID outside safe range without registered reservation | Error | `guid_policy` |
//! | Personal-use asset GUID definition (`2001000000–2001009999`) | Error | `guid_policy` |
//! | Missing `CreatorName` when adding assets | Error | `guid_policy` |
//! | Invalid `GuidRanges` declaration (syntax) | Error | `modinfo_invalid` / `guid_range_declaration` |
//! | Invalid `GuidRanges` reservation (unknown/uncovered/conflict) | Error | `guid_declaration` |
//! | Unregistered asset GUID | Error | `guid_policy` |
//! | Asset GUID outside `CreatorName` and declared `GuidRanges` reservations | Error | `guid_policy` |
//! | Unknown properties in `modinfo.json(c)` | Warning | `modinfo_unknown_field` |
//! | Invalid DLC declaration | Warning | `modinfo_dlc_invalid` |
//! | Non-UTF-8 `modinfo.json(c)` | Warning | `modinfo_non_utf8` |
//! | Resource path contains uppercase letters or spaces | Warning | `path_format` |
//! | Malformed XML | Warning | `xml_syntax` / `xml_comment` |
//! | Invalid ModOp or XPath | Warning | `missing_type`/`modops_warning` (ModOps); XPath needs patch execution |
//! | Broken include | Warning | `include_file` / `include_path` |
//! | Unmatched operation target | Warning | needs game-data patch simulation (skipped) |
//! | Engine mutation target limit exceeded | Warning | needs game-data patch simulation (skipped) |
//!
//! Checks that need no game data:
//!
//! * `modinfo.json` UTF-8/JSON/schema validation, unknown-property warnings,
//!   DLC declaration warnings, `GuidRanges` syntax + registry authorization;
//! * resource path format warnings (`data/`, `addondata/`, `scripts/`);
//! * every `.xml` file under the mod root: well-formedness, XML comments
//!   with `--`, `Include` files (missing/escaping the mod root), `ModOp`
//!   without `Type`; `assets.xml` additionally runs [`ModOpsDocument`]
//!   structural validation and the Anno 1800 ModOps compatibility lint
//!   ([`crate::compat::check_anno_1800`]);
//! * new-asset GUID publication checks ([`crate::guidranges`]) using
//!   `CreatorName`, `GuidRanges` and an optional loaded registry (live file or
//!   the bundled snapshot via `--no-guidranges`).
//!
//! XPath syntax/execution, unmatched operation targets and the engine
//! mutation target limit require the retail archives and the patch engine, so
//! they are skipped and reported via `complete = false` / `skipped` (like
//! `annomod check` without `--rda`).
//!
//! Check severity notes: malformed XML and ModOps structural findings are
//! warnings (2026 rules); the 117/2070-only ModOp compatibility lint codes
//! (`short_op_1800`, `modvalue_1800`, …) remain errors in this port.
//!
//! Upstream source references (`_research/upstream-research/clones/anno-mod-loader/`):
//! `docs/annomod.md` "Check Mods" options/rules (lines 12–67);
//! `cmd/annomod/src/check_command.cc` `checkCommand` (line 84: discovery,
//! `path-format`, `xml-syntax`, include cycle, `patch-skipped`);
//! `check_xml.cc` `checkCreatorName`/`checkXml` (lines 5/24: `creator-missing`,
//! `modop-type`, `modop-element`, `include-*`, `xml-comment`);
//! `check_schema.cc` `checkMetadata`/`checkSchema` (lines 123/261: metadata
//! encoding/JSON/unknown-property/DLC warnings); `check_guid.cc` `checkGuids`
//! (line 180: `guid-personal`, `guid-invalid`, `guid-unregistered`,
//! `guid-ownership`, `guid-declaration`, snapshot skipping);
//! `check_build.cc` `buildValidator` (line 49: build checks).

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use modtool_core::asset_xml::{DiagnosticKind, Document};
use serde::{Deserialize, Serialize};

use crate::ASSETS_XML_RELATIVE_PATH;
use crate::compat::{CompatSeverity, check_anno_1800};
use crate::guidranges::{
    GuidIssue, GuidRangeRegistry, check_new_asset_guids_with_options,
    validate_guid_range_declarations,
};
use crate::modinfo::{MODINFO_FILE, ModInfo, ModInfoError};
use crate::modops::{IssueCode, ModOpsDocument, ModOpsError, Severity};

/// JSONC variant of the top-level metadata file name.
const MODINFO_JSONC_FILE: &str = "modinfo.jsonc";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CheckSeverity {
    Error,
    Warning,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckFinding {
    pub severity: CheckSeverity,
    pub code: String,
    pub message: String,
}

impl CheckFinding {
    fn error(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            severity: CheckSeverity::Error,
            code: code.into(),
            message: message.into(),
        }
    }

    fn warning(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            severity: CheckSeverity::Warning,
            code: code.into(),
            message: message.into(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModCheckReport {
    /// Mod root folder (or derived parent for a direct file path).
    pub root: PathBuf,
    pub modinfo_path: Option<PathBuf>,
    pub assets_xml: Option<PathBuf>,
    pub modinfo: Option<ModInfo>,
    pub operations: usize,
    pub guids_used: Vec<u32>,
    pub findings: Vec<CheckFinding>,
    /// `false` when any check was skipped (the offline check never executes
    /// game-data XPath/patch checks, so this is normally `false`).
    #[serde(default)]
    pub complete: bool,
    /// Human-readable names/reasons of skipped check stages.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skipped: Vec<String>,
}

impl ModCheckReport {
    pub fn errors(&self) -> usize {
        self.findings
            .iter()
            .filter(|finding| finding.severity == CheckSeverity::Error)
            .count()
    }

    pub fn warnings(&self) -> usize {
        self.findings
            .iter()
            .filter(|finding| finding.severity == CheckSeverity::Warning)
            .count()
    }

    pub fn is_ok(&self) -> bool {
        self.errors() == 0
    }

    fn skip(&mut self, reason: impl Into<String>) {
        self.complete = false;
        self.skipped.push(reason.into());
    }
}

const ASSETS_SUFFIX: [&str; 6] = ["data", "config", "export", "main", "asset", "assets.xml"];

/// Directories ignored by the recursive mod scan (mirrors `annomod check`).
const IGNORED_DIRS: [&str; 7] = [
    ".git",
    ".modcache",
    ".vanilla",
    ".vscode",
    "tests",
    "node_modules",
    "out",
];

/// Top-level folders whose file paths must be lowercase without spaces.
const RESOURCE_ROOTS: [&str; 3] = ["data", "addondata", "scripts"];

fn is_modinfo_file_name(name: &str) -> bool {
    name.eq_ignore_ascii_case(MODINFO_FILE) || name.eq_ignore_ascii_case(MODINFO_JSONC_FILE)
}

/// Find `modinfo.jsonc` or `modinfo.json` directly inside `root`,
/// case-insensitively, preferring the JSONC file.
fn find_modinfo(root: &Path) -> Option<PathBuf> {
    let entries = std::fs::read_dir(root).ok()?;
    let mut json = None;
    let mut jsonc = None;
    for entry in entries.flatten() {
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if !file_type.is_file() || file_type.is_symlink() {
            continue;
        }
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.eq_ignore_ascii_case(MODINFO_JSONC_FILE) {
            jsonc = Some(entry.path());
        } else if name.eq_ignore_ascii_case(MODINFO_FILE) {
            json = Some(entry.path());
        }
    }
    jsonc.or(json)
}

fn resolve_paths(path: &Path) -> (PathBuf, Option<PathBuf>, PathBuf) {
    if path.is_file() {
        let file_name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        if is_modinfo_file_name(&file_name) {
            let root = path.parent().unwrap_or(path).to_path_buf();
            let assets = root.join(ASSETS_XML_RELATIVE_PATH);
            return (root, Some(path.to_path_buf()), assets);
        }
        // assets.xml (or another ModOps file) inside a standard mod layout.
        let components: Vec<_> = path.components().collect();
        let suffix_matches = components.len() >= ASSETS_SUFFIX.len()
            && components[components.len() - ASSETS_SUFFIX.len()..]
                .iter()
                .zip(ASSETS_SUFFIX.iter())
                .all(|(component, expected)| {
                    component
                        .as_os_str()
                        .to_string_lossy()
                        .eq_ignore_ascii_case(expected)
                });
        let root = if suffix_matches {
            let root_len = components.len() - ASSETS_SUFFIX.len();
            components[..root_len].iter().collect::<PathBuf>()
        } else {
            path.parent().unwrap_or(path).to_path_buf()
        };
        let modinfo_path = find_modinfo(&root);
        return (root, modinfo_path, path.to_path_buf());
    }
    let root = path.to_path_buf();
    let modinfo_path = find_modinfo(&root);
    let assets = root.join(ASSETS_XML_RELATIVE_PATH);
    (root, modinfo_path, assets)
}

/// Recursively list regular files under `root` as `/`-separated relative
/// paths, skipping symlinks, ignored directories and nested mod folders.
fn walk_mod_files(root: &Path) -> Vec<String> {
    let mut files = Vec::new();
    if root.is_dir() {
        walk_dir(root, root, &mut files);
    }
    files.sort();
    files
}

fn walk_dir(root: &Path, dir: &Path, files: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if file_type.is_symlink() {
            continue;
        }
        if file_type.is_dir() {
            if IGNORED_DIRS.contains(&name.as_str()) {
                continue;
            }
            let nested_mod = find_modinfo(&path).is_some();
            if nested_mod {
                continue;
            }
            walk_dir(root, &path, files);
        } else if file_type.is_file()
            && let Ok(relative) = path.strip_prefix(root)
        {
            let relative = relative
                .components()
                .map(|component| component.as_os_str().to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join("/");
            if !relative.is_empty() {
                files.push(relative);
            }
        }
    }
}

fn is_resource_path(relative: &str) -> bool {
    relative
        .split('/')
        .next()
        .is_some_and(|first| RESOURCE_ROOTS.contains(&first.to_ascii_lowercase().as_str()))
}

fn has_invalid_path_format(relative: &str) -> bool {
    relative.chars().any(|ch| ch.is_uppercase() || ch == ' ')
}

/// Resolve an `Include@File` path relative to the including file (or the mod
/// root when it starts with `/`). Returns `None` when the path escapes the
/// mod root.
fn resolve_include(root: &Path, file_relative: &str, include: &str) -> Option<PathBuf> {
    let include = include.replace('\\', "/");
    let mut parts: Vec<String> = Vec::new();
    let relative = if let Some(rest) = include.strip_prefix('/') {
        rest
    } else {
        if let Some((dir, _)) = file_relative.rsplit_once('/') {
            for part in dir.split('/') {
                if !part.is_empty() {
                    parts.push(part.to_owned());
                }
            }
        }
        include.as_str()
    };
    for segment in relative.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            other => {
                // Drive letters, alternate data streams and similar Windows
                // path tricks are never valid mod-relative segments.
                if other.contains(':') {
                    return None;
                }
                parts.push(other.to_owned());
            }
        }
    }
    if parts.is_empty() {
        return None;
    }
    let mut path = root.to_path_buf();
    for part in &parts {
        path.push(part);
    }
    Some(path)
}

fn check_includes(
    document: &Document,
    root: &Path,
    file_relative: &str,
    findings: &mut Vec<CheckFinding>,
) {
    let Some(document_root) = document.root_element() else {
        return;
    };
    if document.name(document_root) != Some("ModOps") {
        return;
    }
    let canonical_root = std::fs::canonicalize(root).ok();
    for node in document.descendants_named(document_root, "Include") {
        let raw = document.attr(node, "File").unwrap_or_default().into_owned();
        if raw.trim().is_empty() {
            findings.push(CheckFinding::warning(
                "include_file",
                format!("{file_relative}: Include requires File"),
            ));
            continue;
        }
        let Some(target) = resolve_include(root, file_relative, &raw) else {
            findings.push(CheckFinding::warning(
                "include_path",
                format!("{file_relative}: Include must stay inside its mod root: {raw}"),
            ));
            continue;
        };
        if !target.is_file() {
            findings.push(CheckFinding::warning(
                "include_file",
                format!("{file_relative}: Include file not found: {raw}"),
            ));
            continue;
        }
        if let (Some(canonical_root), Ok(canonical_target)) =
            (canonical_root.as_ref(), std::fs::canonicalize(&target))
            && !canonical_target.starts_with(canonical_root)
        {
            findings.push(CheckFinding::warning(
                "include_path",
                format!("{file_relative}: Include must stay inside its mod root: {raw}"),
            ));
        }
    }
}

/// Check one non-assets XML file for well-formedness, invalid XML comments,
/// `ModOp` without `Type` and broken includes.
fn check_extra_xml_file(
    root: &Path,
    relative: &str,
    findings: &mut Vec<CheckFinding>,
    report_state: &mut (bool, Vec<String>),
) {
    let path = root.join(relative.replace('/', std::path::MAIN_SEPARATOR_STR));
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(error) => {
            findings.push(CheckFinding::warning(
                "file_read",
                format!("{relative}: cannot read file: {error}"),
            ));
            report_state.0 = false;
            report_state.1.push(format!("read:{relative}"));
            return;
        }
    };
    let document = match Document::parse_bytes(&bytes) {
        Ok(document) => document,
        Err(error) => {
            findings.push(CheckFinding::warning(
                "xml_syntax",
                format!("{relative}: Malformed XML: {error}"),
            ));
            report_state.0 = false;
            report_state.1.push(format!("xml:{relative}"));
            return;
        }
    };
    let mut malformed = false;
    for diagnostic in document.diagnostics() {
        match diagnostic.kind() {
            DiagnosticKind::EncodingFallback | DiagnosticKind::UnknownEntity => {}
            DiagnosticKind::MalformedComment => findings.push(CheckFinding::warning(
                "xml_comment",
                format!("{relative}: nested comments and -- inside XML comments are invalid"),
            )),
            _ => {
                findings.push(CheckFinding::warning(
                    "xml_syntax",
                    format!("{relative}: Malformed XML: {diagnostic}"),
                ));
                malformed = true;
            }
        }
    }
    if malformed {
        report_state.0 = false;
        report_state.1.push(format!("xml:{relative}"));
    }
    if let Some(document_root) = document.root_element()
        && document.name(document_root) == Some("ModOps")
    {
        for node in document.descendants_named(document_root, "ModOp") {
            if document
                .attr(node, "Type")
                .is_none_or(|value| value.trim().is_empty())
            {
                findings.push(CheckFinding::warning(
                    "modop_type",
                    format!("{relative}: ModOp requires Type attribute"),
                ));
            }
        }
        check_includes(&document, root, relative, findings);
    }
}

fn has_asset_definitions(document: &Document) -> bool {
    let Some(document_root) = document.root_element() else {
        return false;
    };
    for node in document.descendants_named(document_root, "Asset") {
        let has_guid = document
            .find_path(node, &["Values", "Standard", "GUID"])
            .and_then(|guid| document.text_content(guid))
            .is_some_and(|text| !text.trim().is_empty());
        let has_template = document.child(node, "Template").is_some()
            || document.child(node, "BaseAssetGUID").is_some();
        if has_guid && has_template {
            return true;
        }
    }
    false
}

const SHARED_POOLS_MOD_ID: &str = "shared-pools-and-definitions";

/// Check a mod folder (or `modinfo.json(c)` / `assets.xml` path) and return
/// the report. Never fails hard: unreadable/missing files become findings.
///
/// `registry`:
/// * `Some(live)` → current-registry checks (unknown declarations/GUIDs are
///   errors);
/// * `Some(GuidRangeRegistry::bundled_1800())` → bundled snapshot mode
///   (`--no-guidranges`: unknown reservations/unregistered GUIDs skipped);
/// * `None` → only registry-independent checks (personal-use, safe range,
///   missing CreatorName).
pub fn check_mod_path(path: &Path, registry: Option<&GuidRangeRegistry>) -> ModCheckReport {
    let (root, modinfo_path, assets_path) = resolve_paths(path);
    let mut report = ModCheckReport {
        root: root.clone(),
        modinfo_path: modinfo_path.clone(),
        complete: true,
        ..ModCheckReport::default()
    };
    // Offline check: XPath execution / patch simulation needs game data.
    report.skip("patch-execution (needs game data)");
    if registry.is_some_and(GuidRangeRegistry::is_snapshot) {
        report.skip("guid-snapshot (reservations absent from bundled snapshot are not rejected)");
    }

    // ---- modinfo.json / modinfo.jsonc -------------------------------------
    let info_label = modinfo_path
        .as_ref()
        .and_then(|path| path.file_name())
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| MODINFO_FILE.to_owned());
    let mut metadata_usable = true;
    match &modinfo_path {
        Some(info_path) => match std::fs::read(info_path) {
            Ok(bytes) => match std::str::from_utf8(&bytes) {
                Err(_) => {
                    // 2026 rule: non-UTF-8 metadata is a warning and the
                    // metadata-dependent checks are skipped.
                    report.findings.push(CheckFinding::warning(
                        "modinfo_non_utf8",
                        format!(
                            "{info_label} is not valid UTF-8; metadata-dependent checks were skipped"
                        ),
                    ));
                    report.skip("metadata (non-UTF-8)");
                    metadata_usable = false;
                }
                Ok(text) => match ModInfo::from_json_str(text) {
                    Ok(info) => {
                        if let Err(error) = info.validate_without_dlc_errors() {
                            match &error {
                                ModInfoError::InvalidGuidRange(_) => {
                                    report.findings.push(CheckFinding::error(
                                        "guid_range_declaration",
                                        format!("{info_label}: {error}"),
                                    ));
                                }
                                ModInfoError::UnknownLanguage { .. } => {
                                    report.findings.push(CheckFinding::warning(
                                        "modinfo_unknown_field",
                                        format!("{info_label}: {error}"),
                                    ));
                                    let cleaned = info.without_unknown_languages();
                                    if let Err(error) = cleaned.validate_without_dlc_errors() {
                                        match &error {
                                            ModInfoError::InvalidGuidRange(_) => {
                                                report.findings.push(CheckFinding::error(
                                                    "guid_range_declaration",
                                                    format!("{info_label}: {error}"),
                                                ));
                                            }
                                            _ => {
                                                report.findings.push(CheckFinding::error(
                                                    "modinfo_invalid",
                                                    format!("{info_label}: {error}"),
                                                ));
                                            }
                                        }
                                    }
                                }
                                _ => {
                                    report.findings.push(CheckFinding::error(
                                        "modinfo_invalid",
                                        format!("{info_label}: {error}"),
                                    ));
                                }
                            }
                        }
                        match ModInfo::unknown_fields(text) {
                            Ok(unknown) => {
                                for property in unknown {
                                    report.findings.push(CheckFinding::warning(
                                        "modinfo_unknown_field",
                                        format!("{info_label}: unknown property {property:?}"),
                                    ));
                                }
                            }
                            Err(error) => report.findings.push(CheckFinding::error(
                                "modinfo_invalid",
                                format!("{info_label}: {error}"),
                            )),
                        }
                        match ModInfo::dlc_declaration_warnings(text) {
                            Ok(warnings) => {
                                for warning in warnings {
                                    report.findings.push(CheckFinding::warning(
                                        "modinfo_dlc_invalid",
                                        format!("{info_label}: {warning}"),
                                    ));
                                }
                            }
                            Err(error) => report.findings.push(CheckFinding::error(
                                "modinfo_invalid",
                                format!("{info_label}: {error}"),
                            )),
                        }
                        // GuidRanges declarations checked against the loaded
                        // registry (skip when the declaration syntax itself
                        // was already reported as invalid).
                        if let Some(registry) = registry
                            && !matches!(
                                info.validate_without_dlc_errors(),
                                Err(ModInfoError::InvalidGuidRange(_))
                            )
                        {
                            for issue in
                                validate_guid_range_declarations(&info.guid_ranges, registry)
                            {
                                report.findings.push(CheckFinding::error(
                                    "guid_declaration",
                                    issue.to_string(),
                                ));
                            }
                        }
                        report.modinfo = Some(info);
                    }
                    Err(error) => {
                        report.findings.push(CheckFinding::error(
                            "modinfo_invalid",
                            format!("{info_label}: {error}"),
                        ));
                        metadata_usable = false;
                    }
                },
            },
            Err(error) => {
                report.findings.push(CheckFinding::error(
                    "modinfo_invalid",
                    format!("{info_label}: I/O error: {error}"),
                ));
                metadata_usable = false;
            }
        },
        None => report.findings.push(CheckFinding::warning(
            "modinfo_missing",
            "modinfo.json is missing (optional for manually installed Anno 1800 mods, required for mod.io and collection sub-folders)",
        )),
    }

    // ---- mod file scan: resource path format + extra XML files -----------
    let files = walk_mod_files(&root);
    for relative in &files {
        if is_resource_path(relative) && has_invalid_path_format(relative) {
            report.findings.push(CheckFinding::warning(
                "path_format",
                format!("Resource path must be lowercase and contain no spaces: {relative}"),
            ));
        }
    }

    // ---- assets.xml -------------------------------------------------------
    if !assets_path.is_file() {
        report.findings.push(CheckFinding::error(
            "assets_missing",
            format!("assets.xml not found at {}", assets_path.display()),
        ));
        report.skip("assets.xml (missing)");
        return report;
    }
    report.assets_xml = Some(assets_path.clone());
    let assets_relative = assets_path
        .strip_prefix(&root)
        .map(|relative| {
            relative
                .components()
                .map(|component| component.as_os_str().to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join("/")
        })
        .unwrap_or_else(|_| ASSETS_XML_RELATIVE_PATH.to_owned());
    let document = match ModOpsDocument::parse_file(&assets_path) {
        Ok(document) => document,
        Err(ModOpsError::Xml(error)) => {
            // 2026 rule: malformed XML → Warning.
            report.findings.push(CheckFinding::warning(
                "xml_syntax",
                format!("assets.xml: Malformed XML: {error}"),
            ));
            report.skip("xml (assets.xml malformed)");
            let mut state = (report.complete, report.skipped.clone());
            for relative in &files {
                if is_xml_file(relative) && !is_assets_relative(relative) {
                    check_extra_xml_file(&root, relative, &mut report.findings, &mut state);
                }
            }
            report.complete = state.0;
            report.skipped = state.1;
            return report;
        }
        Err(error) => {
            report.findings.push(CheckFinding::error(
                "assets_xml_invalid",
                format!("assets.xml: {error}"),
            ));
            report.skip("assets.xml (unreadable)");
            return report;
        }
    };
    report.operations = document.ops().len();
    let mut xml_malformed = false;
    for issue in document.issues() {
        if issue.code == IssueCode::Xml {
            if issue.severity == Severity::Error {
                // 2026 rule: malformed XML → Warning (`xml-syntax`).
                report.findings.push(CheckFinding::warning(
                    "xml_syntax",
                    format!("assets.xml: Malformed XML: {}", issue.message),
                ));
                xml_malformed = true;
            } else {
                report.findings.push(CheckFinding::warning(
                    "modops_warning",
                    issue.message.clone(),
                ));
            }
            continue;
        }
        if issue.severity == Severity::Error
            && matches!(
                issue.code,
                IssueCode::MissingType | IssueCode::UnknownModOpType
            )
        {
            // Reported by the Anno 1800 compatibility lint below (`missing_type`
            // / `unknown_type`, warnings).
            continue;
        }
        // 2026 rule: invalid ModOp → Warning (structural findings from the
        // strict legacy validator are reported as warnings in `mods check`).
        report.findings.push(CheckFinding::warning(
            "modops_warning",
            issue.message.clone(),
        ));
    }
    if xml_malformed {
        report.skip("xml (assets.xml malformed)");
    }

    // ---- Anno 1800 ModOps subset -----------------------------------------
    for finding in check_anno_1800(&document) {
        let code = finding.code.to_owned();
        let message = format!("{}: {}", finding.location, finding.message);
        report.findings.push(match finding.severity {
            CompatSeverity::Error => CheckFinding::error(code, message),
            CompatSeverity::Warning => CheckFinding::warning(code, message),
        });
    }
    // Includes in assets.xml itself.
    check_includes(
        document.document(),
        &root,
        &assets_relative,
        &mut report.findings,
    );

    // ---- remaining XML files ---------------------------------------------
    let mut state = (report.complete, report.skipped.clone());
    for relative in &files {
        if is_xml_file(relative)
            && !is_assets_relative(relative)
            && !relative.eq_ignore_ascii_case(&assets_relative)
        {
            check_extra_xml_file(&root, relative, &mut report.findings, &mut state);
        }
    }
    report.complete = state.0;
    report.skipped = state.1;

    // ---- new-asset GUID publication rules ---------------------------------
    let guids: Vec<u32> = document
        .standard_guids()
        .iter()
        .map(|guid| u32::from(*guid))
        .collect();
    report.guids_used = guids.clone();
    let creator = report
        .modinfo
        .as_ref()
        .and_then(|info| info.creator_name.as_deref());
    let declarations = report
        .modinfo
        .as_ref()
        .map(|info| info.guid_ranges.as_slice())
        .unwrap_or(&[]);
    let mod_id = report
        .modinfo
        .as_ref()
        .map(|info| info.mod_id.trim())
        .unwrap_or_default();
    let has_definitions = has_asset_definitions(document.document());
    let creator_present =
        creator.is_some_and(|name| !crate::guidranges::creator_key(name).is_empty());
    // 2026 rule: missing CreatorName is an error only when the mod adds
    // asset definitions (`GUID` + `Template`/`BaseAssetGUID`); the legacy
    // shared-pools mod intentionally has no single creator.
    let require_creator =
        metadata_usable && !creator_present && has_definitions && mod_id != SHARED_POOLS_MOD_ID;
    let effective_creator = if metadata_usable { creator } else { None };
    let effective_declarations: &[crate::modinfo::GuidRangeDeclaration] =
        if metadata_usable { declarations } else { &[] };
    let invalid_reservations: BTreeSet<String> = if metadata_usable {
        registry
            .map(|registry| {
                validate_guid_range_declarations(declarations, registry)
                    .into_iter()
                    .map(|issue| issue.owner().to_owned())
                    .collect()
            })
            .unwrap_or_default()
    } else {
        BTreeSet::new()
    };
    for issue in check_new_asset_guids_with_options(
        &guids,
        effective_creator,
        effective_declarations,
        registry,
        require_creator,
    ) {
        if let GuidIssue::UnregisteredReservation { reservation, .. } = &issue
            && invalid_reservations.contains(reservation)
        {
            // Already reported as `guid_declaration` by the declaration check.
            continue;
        }
        report
            .findings
            .push(CheckFinding::error("guid_policy", issue.to_string()));
    }
    report
}

fn is_xml_file(relative: &str) -> bool {
    relative
        .rsplit_once('.')
        .is_some_and(|(_, extension)| extension.eq_ignore_ascii_case("xml"))
}

fn is_assets_relative(relative: &str) -> bool {
    relative.eq_ignore_ascii_case(ASSETS_XML_RELATIVE_PATH)
}
