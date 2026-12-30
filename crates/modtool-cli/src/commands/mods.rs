//! `mods` command handler: compile legacy mod projects, install mod folders
//! safely and clone ModOps wrappers.

use anyhow::{Context, Result, bail};
use modtool_mods::{
    CloneOptions, CompileOptions, GuidRangeDeclaration, InstallRequest, ModStore, WriteOptions,
    check_new_asset_guids, clone_modops_file, compile_to_mod_folder_with,
};
use serde_json::json;

use crate::cli::{ModsArgs, ModsCommand};
use crate::support::mods::{
    install_action_name, load_guid_registry, metadata_from_flags, modinfo_from_flags,
    parse_collision, parse_guid,
};
use crate::support::output::write_output;

pub(crate) fn run(args: &ModsArgs) -> Result<()> {
    match &args.command {
        ModsCommand::Compile {
            project,
            out,
            recursive,
            no_markers,
            no_resources,
            skip_invalid,
            content_type,
            description,
            modinfo,
            overwrite,
            json,
        } => {
            let mut options = CompileOptions::default();
            if *recursive {
                options = options.recursive();
            }
            if *no_markers {
                options = options.without_markers();
            }
            if *no_resources {
                options.copy_resources = false;
            }
            if *skip_invalid {
                options = options.skip_invalid_fragments();
            }
            if let Some(metadata) = metadata_from_flags(content_type, description)? {
                options = options.with_metadata(metadata);
            }
            let modinfo_value = modinfo_from_flags(modinfo)?;
            let registry = match &modinfo.guid_registry {
                Some(path) => Some(load_guid_registry(path)?),
                None => None,
            };
            if let Some(modinfo_value) = &modinfo_value {
                options = options.with_modinfo(modinfo_value.clone());
            }
            let write_options = WriteOptions {
                overwrite: *overwrite,
            };
            let outcome = compile_to_mod_folder_with(project, out, &options, &write_options)
                .with_context(|| format!("cannot compile project {}", project.display()))?;
            let operations: usize = outcome
                .compiled
                .fragments
                .iter()
                .map(|fragment| fragment.op_count)
                .sum();
            let guids: Vec<String> = outcome
                .compiled
                .guids_used
                .iter()
                .map(ToString::to_string)
                .collect();
            // Updated Anno Mod Loader publication checks
            // (https://jakobharder.github.io/anno-mod-loader/annomod/#check-mods):
            // run when modinfo or a GUID range registry is supplied.
            let guid_issues: Vec<String> = if modinfo_value.is_some() || registry.is_some() {
                let creator = modinfo_value
                    .as_ref()
                    .and_then(|value| value.creator_name.as_deref());
                let declarations: &[GuidRangeDeclaration] = modinfo_value
                    .as_ref()
                    .map(|value| value.guid_ranges.as_slice())
                    .unwrap_or(&[]);
                let guids_u32: Vec<u32> = outcome
                    .compiled
                    .guids_used
                    .iter()
                    .map(|guid| u32::from(*guid))
                    .collect();
                check_new_asset_guids(&guids_u32, creator, declarations, registry.as_ref())
                    .into_iter()
                    .map(|issue| issue.to_string())
                    .collect()
            } else {
                Vec::new()
            };
            if *json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&json!({
                        "out_dir": outcome.written.out_dir.display().to_string(),
                        "fragments": outcome.compiled.fragments.len(),
                        "operations": operations,
                        "files": outcome.written.files,
                        "replaced_existing": outcome.written.replaced_existing,
                        "guids_used": guids,
                        "warnings": outcome.compiled.issues.len(),
                        "skipped_fragments": outcome.compiled.skipped.len(),
                        "leftover_paths": outcome.written.leftover_paths.iter().map(|p| p.display().to_string()).collect::<Vec<_>>(),
                        "modinfo": modinfo_value.as_ref().map(|value| json!({
                            "mod_id": value.mod_id,
                            "version": value.version,
                            "creator_name": value.creator_name,
                            "load_after_ids": value.load_after_ids,
                            "late_phase": value.is_late_phase(),
                        })),
                        "guid_registry_loaded": registry.is_some(),
                        "guid_issues": guid_issues,
                    }))?
                );
            } else {
                println!(
                    "compiled {} fragment(s), {} operation(s), {} file(s) -> {}",
                    outcome.compiled.fragments.len(),
                    operations,
                    outcome.written.files.len(),
                    outcome.written.out_dir.display()
                );
                if let Some(modinfo_value) = &modinfo_value {
                    println!(
                        "modinfo.json: ModID {} version {} (Anno {})",
                        modinfo_value.mod_id,
                        modinfo_value.version,
                        modinfo_value.anno.unwrap_or(7)
                    );
                }
                if !outcome.compiled.issues.is_empty() {
                    println!("warnings: {}", outcome.compiled.issues.len());
                    for issue in outcome.compiled.issues.iter().take(10) {
                        println!("  {}: {}", issue.source, issue.issue.message);
                    }
                }
                if !outcome.compiled.skipped.is_empty() {
                    println!(
                        "skipped invalid fragments: {}",
                        outcome.compiled.skipped.len()
                    );
                }
                if !guids.is_empty() {
                    println!("GUIDs used: {}", guids.join(", "));
                }
                if !guid_issues.is_empty() {
                    println!(
                        "GUID publication checks: {} issue(s) (annomod rules)",
                        guid_issues.len()
                    );
                    for issue in guid_issues.iter().take(20) {
                        println!("  {issue}");
                    }
                }
            }
        }
        ModsCommand::Install {
            source,
            mods_dir,
            name,
            collision,
            dry_run,
            content_type,
            description,
            modinfo,
            json,
        } => {
            let collision = parse_collision(collision)?;
            let mut request = InstallRequest::new(source).with_collision(collision);
            if let Some(name) = name {
                request = request.with_name(name);
            }
            if let Some(metadata) = metadata_from_flags(content_type, description)? {
                request = request.with_metadata(metadata);
            }
            let modinfo_value = modinfo_from_flags(modinfo)?;
            let registry = match &modinfo.guid_registry {
                Some(path) => Some(load_guid_registry(path)?),
                None => None,
            };
            if let Some(modinfo_value) = &modinfo_value {
                request = request.with_modinfo(modinfo_value.clone());
            }
            if *dry_run {
                request = request.dry_run();
            }
            let outcome = ModStore::new(mods_dir)
                .install(&request)
                .with_context(|| format!("cannot install mod {}", source.display()))?;
            // Publication checks on the installed mod's assets.xml (same
            // annomod rules as `mods compile`).
            if modinfo_value.is_some() || registry.is_some() {
                let assets_path = source.join(modtool_mods::ASSETS_XML_RELATIVE_PATH);
                match modtool_mods::ModOpsDocument::parse_file(&assets_path) {
                    Ok(document) => {
                        let creator = modinfo_value
                            .as_ref()
                            .and_then(|value| value.creator_name.as_deref());
                        let declarations: &[GuidRangeDeclaration] = modinfo_value
                            .as_ref()
                            .map(|value| value.guid_ranges.as_slice())
                            .unwrap_or(&[]);
                        let guids: Vec<u32> = document
                            .standard_guids()
                            .iter()
                            .map(|guid| u32::from(*guid))
                            .collect();
                        let issues =
                            check_new_asset_guids(&guids, creator, declarations, registry.as_ref());
                        for issue in &issues {
                            eprintln!("GUID publication check: {issue}");
                        }
                    }
                    Err(error) => {
                        eprintln!("GUID publication check skipped: {error}");
                    }
                }
            }
            if *json {
                println!("{}", serde_json::to_string_pretty(&outcome)?);
            } else {
                let verb = if outcome.dry_run { "plan" } else { "installed" };
                println!(
                    "{verb}: {} -> {} [{}]",
                    outcome.source.display(),
                    outcome.target.display(),
                    install_action_name(outcome.action)
                );
                if let Some(backup) = &outcome.backup_path {
                    println!("backup: {}", backup.display());
                }
                println!("files: {}", outcome.files.len());
                if outcome.modtool_comment_inserted {
                    println!("inserted ModTool comment into assets.xml");
                }
                for warning in &outcome.xml_warnings {
                    println!("warning: {}", warning.message);
                }
                for leftover in &outcome.leftover_paths {
                    println!("leftover recovery path: {}", leftover.display());
                }
            }
        }
        ModsCommand::Clone {
            file,
            new_guid,
            old_guid,
            anchor,
            out,
            overwrite,
            json,
        } => {
            let new_guid = parse_guid(new_guid, "--new-guid")?;
            let anchor = parse_guid(anchor, "--anchor")?;
            let mut options = CloneOptions::new().with_anchor(anchor);
            if let Some(old_guid) = old_guid {
                options = options.expect_old_guid(parse_guid(old_guid, "--old-guid")?);
            }
            let result = clone_modops_file(file, new_guid, &options)
                .with_context(|| format!("cannot clone {}", file.display()))?;
            write_output(out, &result.xml, *overwrite)
                .with_context(|| format!("cannot write {}", out.display()))?;
            if *json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&json!({
                        "old_guid": result.old_guid.to_string(),
                        "new_guid": result.new_guid.to_string(),
                        "anchor_guid": result.anchor_guid.to_string(),
                        "op_type": result.op_type,
                        "out": out.display().to_string(),
                        "bytes": result.xml.len(),
                    }))?
                );
            } else {
                println!(
                    "cloned {} -> {} (anchor {}, operation type {}): {}",
                    result.old_guid,
                    result.new_guid,
                    result.anchor_guid,
                    result.op_type,
                    out.display()
                );
            }
        }
        ModsCommand::Check {
            path,
            guid_registry,
            no_guidranges,
            warnings_as_errors,
            json,
        } => {
            // `--no-guidranges` uses the embedded 2026-12-29 Anno 1800
            // snapshot in bundled/snapshot mode (offline equivalent of
            // `annomod check --no-guidranges`; no network access).
            let registry = if *no_guidranges {
                Some(modtool_mods::GuidRangeRegistry::bundled_1800())
            } else {
                match guid_registry {
                    Some(registry_path) => Some(load_guid_registry(registry_path)?),
                    None => None,
                }
            };
            let registry_label = if *no_guidranges {
                "bundled"
            } else if registry.is_some() {
                "loaded"
            } else {
                "not loaded"
            };
            let report = modtool_mods::check_mod_path(path, registry.as_ref());
            if *json {
                let mut value = serde_json::to_value(&report)?;
                if let Some(object) = value.as_object_mut() {
                    object.insert(
                        "summary".to_owned(),
                        json!({
                            "errors": report.errors(),
                            "warnings": report.warnings(),
                            "complete": report.complete,
                            "skipped": report.skipped,
                            "warnings_as_errors": warnings_as_errors,
                            "guid_registry": registry_label,
                        }),
                    );
                }
                println!("{}", serde_json::to_string_pretty(&value)?);
            } else {
                println!(
                    "mod check: {} ({} operation(s), {} asset GUID(s), registry {}, complete: {})",
                    report.root.display(),
                    report.operations,
                    report.guids_used.len(),
                    registry_label,
                    report.complete
                );
                for finding in &report.findings {
                    let label = match finding.severity {
                        modtool_mods::CheckSeverity::Error => "error",
                        modtool_mods::CheckSeverity::Warning => "warning",
                    };
                    println!("  {label} [{}]: {}", finding.code, finding.message);
                }
                println!(
                    "{} error(s), {} warning(s)",
                    report.errors(),
                    report.warnings()
                );
                if !report.complete {
                    println!("some checks skipped: {}", report.skipped.join("; "));
                }
            }
            let failed = !report.is_ok() || (*warnings_as_errors && report.warnings() > 0);
            if failed {
                let suffix = if *warnings_as_errors && report.warnings() > 0 {
                    " (warnings treated as errors)"
                } else {
                    ""
                };
                bail!(
                    "mod check failed: {} error(s), {} warning(s){suffix}",
                    report.errors(),
                    report.warnings()
                );
            }
        }
    }
    Ok(())
}
