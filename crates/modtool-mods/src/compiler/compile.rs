//! Joins the fragments of a mod

use super::*;

/// Compile in-memory fragments in the order given.
pub fn compile_fragments(
    fragments: &[ModOpsFragment],
    options: &CompileOptions,
) -> Result<CompiledMod, CompileError> {
    let inputs: Vec<FragmentInput> = fragments
        .iter()
        .map(|fragment| FragmentInput {
            name: fragment.name.clone(),
            source_path: None,
            parsed: ModOpsDocument::parse(&fragment.xml).map_err(|error| vec![fatal_issue(error)]),
        })
        .collect();
    compile_inputs(inputs, options, Vec::new())
}

/// Compile a project directory into the in-memory mod representation.
///
/// Project layout (PACKMOD conventions):
///
/// * `*.xml` at the project root are ModOps fragments; with
///   [`CompileOptions::recursive`] XML files in subdirectories (except `data/`)
///   are included too and the marker name is the `/`-separated relative path;
/// * `data/**` is copied into the mod folder, except that the generated
///   `data/config/export/main/asset/assets.xml` replaces any existing copy;
/// * fragments are compiled in project-relative path order.
pub fn compile_project(
    project_dir: &Path,
    options: &CompileOptions,
) -> Result<CompiledMod, CompileError> {
    match fs::metadata(project_dir) {
        Ok(meta) if meta.is_dir() => {}
        Ok(_) => return Err(CompileError::ProjectNotDirectory(project_dir.to_path_buf())),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Err(CompileError::ProjectMissing(project_dir.to_path_buf()));
        }
        Err(source) => {
            return Err(CompileError::Io {
                path: project_dir.to_path_buf(),
                source,
            });
        }
    }
    if let Some(metadata) = &options.metadata {
        metadata.validate()?;
    }
    if let Some(modinfo) = &options.modinfo {
        modinfo.validate()?;
    }
    let root = absolute_path(project_dir);
    let mut fragments: Vec<(String, PathBuf)> = Vec::new();
    scan_fragments(&root, "", options.recursive, &mut fragments)?;
    fragments.sort_by(|a, b| a.0.cmp(&b.0));
    if fragments.is_empty() {
        return Err(CompileError::NoFragments(project_dir.to_path_buf()));
    }
    let mut resources: Vec<CompiledResource> = Vec::new();
    if options.copy_resources {
        let data = root.join("data");
        match symlink_metadata_opt(&data).map_err(|source| CompileError::Io {
            path: data.clone(),
            source,
        })? {
            Some(meta) if is_link_or_reparse(&meta) => {
                return Err(CompileError::UnsafeEntry {
                    path: "data".to_owned(),
                    reason: "symbolic links and reparse points are not allowed in mod projects"
                        .to_owned(),
                });
            }
            Some(meta) if meta.is_dir() => walk_resources(&data, "data", &mut resources)?,
            _ => {}
        }
        resources.sort_by(|a, b| a.relative_path.cmp(&b.relative_path));
    }

    let mut inputs = Vec::with_capacity(fragments.len());
    for (name, path) in fragments {
        let bytes = fs::read(&path).map_err(|source| CompileError::Io {
            path: path.clone(),
            source,
        })?;
        let parsed = ModOpsDocument::parse_bytes(&bytes).map_err(|error| vec![fatal_issue(error)]);
        inputs.push(FragmentInput {
            name,
            source_path: Some(path),
            parsed,
        });
    }
    compile_inputs(inputs, options, resources)
}

struct FragmentInput {
    name: String,
    source_path: Option<PathBuf>,
    parsed: Result<ModOpsDocument, Vec<ModOpsIssue>>,
}

fn fatal_issue(error: ModOpsError) -> ModOpsIssue {
    ModOpsIssue {
        severity: Severity::Error,
        code: IssueCode::Xml,
        message: error.to_string(),
        op: None,
    }
}

pub(super) fn validate_comment_text(text: &str) -> Result<(), CompileError> {
    if text.contains("--") || text.chars().any(char::is_control) {
        return Err(CompileError::InvalidComment(text.to_owned()));
    }
    Ok(())
}

pub(super) fn escape_attribute(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            other => out.push(other),
        }
    }
    out
}

fn validate_fragment_name(name: &str, include_markers: bool) -> Result<String, CompileError> {
    let safe = validate_relative(name)?;
    let normalized = safe.as_slash_string();
    if include_markers && normalized.contains("--") {
        return Err(CompileError::UnsafeEntry {
            path: name.to_owned(),
            reason: "file name cannot be represented inside an XML comment marker".to_owned(),
        });
    }
    Ok(normalized)
}

fn trim_wrapper_line_breaks(inner: &str) -> &str {
    let mut text = inner;
    if let Some(rest) = text.strip_prefix("\r\n") {
        text = rest;
    } else if let Some(rest) = text.strip_prefix('\n') {
        text = rest;
    }
    if let Some(position) = text.rfind(['\n', '\r']) {
        let after = &text[position + 1..];
        if after.chars().all(|ch| ch == ' ' || ch == '\t') {
            let mut end = position;
            if end > 0 && text.as_bytes()[position] == b'\n' && text.as_bytes()[end - 1] == b'\r' {
                end -= 1;
            }
            text = &text[..end];
        }
    }
    if text.trim().is_empty() { "" } else { text }
}

fn compile_inputs(
    inputs: Vec<FragmentInput>,
    options: &CompileOptions,
    resources: Vec<CompiledResource>,
) -> Result<CompiledMod, CompileError> {
    if let Some(metadata) = &options.metadata {
        metadata.validate()?;
    }
    let mut issues: Vec<CompileIssue> = Vec::new();
    let mut skipped: Vec<SkippedFragment> = Vec::new();
    let mut compiled_fragments: Vec<CompiledFragment> = Vec::new();
    let mut bodies: Vec<(String, String)> = Vec::new();
    let mut guids_used: Vec<Guid> = Vec::new();
    let mut definitions: BTreeMap<Guid, Vec<(String, usize)>> = BTreeMap::new();

    for input in inputs {
        let name = validate_fragment_name(&input.name, options.include_markers)?;
        let document = match input.parsed {
            Ok(document) => document,
            Err(issues) => match options.on_invalid_fragment {
                InvalidFragmentPolicy::Fail => {
                    return Err(CompileError::InvalidFragment {
                        fragment: input.name,
                        issues,
                    });
                }
                InvalidFragmentPolicy::Skip => {
                    skipped.push(SkippedFragment { name, issues });
                    continue;
                }
            },
        };
        if document.has_errors() {
            let all_issues = document.issues().to_vec();
            match options.on_invalid_fragment {
                InvalidFragmentPolicy::Fail => {
                    return Err(CompileError::InvalidFragment {
                        fragment: name,
                        issues: all_issues,
                    });
                }
                InvalidFragmentPolicy::Skip => {
                    skipped.push(SkippedFragment {
                        name,
                        issues: all_issues,
                    });
                    continue;
                }
            }
        }
        for issue in document.issues() {
            issues.push(CompileIssue {
                source: name.clone(),
                issue: issue.clone(),
            });
        }
        for op in document.ops() {
            for guid in op.defined_guids() {
                definitions
                    .entry(guid)
                    .or_default()
                    .push((name.clone(), op.index));
            }
        }
        guids_used.extend_from_slice(document.standard_guids());
        // Payload bytes are preserved exactly (including CRLF/LF, indentation
        // and comments); only the per-file wrapper and its own line breaks are
        // removed.
        let payload = trim_wrapper_line_breaks(document.inner()).to_owned();
        bodies.push((name.clone(), payload));
        compiled_fragments.push(CompiledFragment {
            name,
            source_path: input.source_path,
            op_count: document.ops().len(),
        });
    }

    if bodies.is_empty() {
        return Err(CompileError::NoUsableFragments);
    }

    for (guid, locations) in &definitions {
        let distinct_files: BTreeSet<&str> =
            locations.iter().map(|(name, _)| name.as_str()).collect();
        if locations.len() > 1 && distinct_files.len() > 1 {
            let list = locations
                .iter()
                .map(|(name, op)| format!("{name} (ModOp {op})"))
                .collect::<Vec<_>>()
                .join(", ");
            issues.push(CompileIssue {
                source: locations[0].0.clone(),
                issue: ModOpsIssue {
                    severity: Severity::Warning,
                    code: IssueCode::DuplicateGuid,
                    message: format!("asset GUID {guid} is defined by multiple operations: {list}"),
                    op: None,
                },
            });
        }
    }

    let mut assets_xml = String::from("<?xml version=\"1.0\"?>\n<ModOps>\n");
    for (name, payload) in &bodies {
        if options.include_markers {
            assets_xml.push_str(&format!("<!-- START {name} -->\n"));
        }
        if !payload.is_empty() {
            assets_xml.push_str(payload);
            assets_xml.push('\n');
        }
        if options.include_markers {
            assets_xml.push_str(&format!("<!-- END {name} -->\n"));
        }
    }
    assets_xml.push_str("</ModOps>\n");

    // Self-check the assembled document before it can ever reach a mod folder.
    let mut checked =
        ModOpsDocument::parse(&assets_xml).map_err(|error| CompileError::GeneratedInvalid {
            issues: vec![fatal_issue(error)],
        })?;
    if checked.has_errors() {
        return Err(CompileError::GeneratedInvalid {
            issues: checked.issues().to_vec(),
        });
    }
    if let Some(metadata) = &options.metadata {
        let (bytes, _inserted) = metadata.apply_modtool_comment(&checked)?;
        assets_xml = String::from_utf8(bytes).map_err(|_| CompileError::GeneratedInvalid {
            issues: vec![ModOpsIssue {
                severity: Severity::Error,
                code: IssueCode::Xml,
                message: "generated assets.xml was not valid UTF-8 after comment insertion"
                    .to_owned(),
                op: None,
            }],
        })?;
        checked =
            ModOpsDocument::parse(&assets_xml).map_err(|error| CompileError::GeneratedInvalid {
                issues: vec![fatal_issue(error)],
            })?;
        if checked.has_errors() {
            return Err(CompileError::GeneratedInvalid {
                issues: checked.issues().to_vec(),
            });
        }
    }

    Ok(CompiledMod {
        assets_xml,
        fragments: compiled_fragments,
        resources,
        issues,
        skipped,
        guids_used,
        metadata: options.metadata.clone(),
        modinfo: options.modinfo.clone(),
    })
}
