//! `extract-latest` command handler: resolve live winners across the retail
//! archive load order and extract them.

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use anyhow::{Context, Result, anyhow, bail};
use modtool_core::hash::sha256_bytes;
use modtool_core::path::SafeRelativePath;
use modtool_formats::game::{LatestEntry, discover_latest};
use modtool_formats::rda::RdaArchive;
use serde_json::{Value, json};

use crate::cli::ExtractLatestArgs;
use crate::support::filter::{build_filter, filter_matches};
use crate::support::output::write_output;

fn default_latest_filters() -> Vec<String> {
    vec![
        "data/config/export/main/asset/assets.xml".to_string(),
        "data/config/export/main/asset/templates.xml".to_string(),
        "data/config/export/main/asset/properties.xml".to_string(),
        "data/config/export/main/asset/datasets.xml".to_string(),
        "data/config/gui/texts_*.xml".to_string(),
        "data/eoy21/config/game/assets/scenario/config/export/main/asset/assets.xml".to_string(),
        "data/dlc*/scenario*/config/game/assets/scenario/config/export/main/asset/assets.xml"
            .to_string(),
    ]
}

pub(crate) fn run(args: &ExtractLatestArgs) -> Result<()> {
    let filters = if args.filters.is_empty() {
        default_latest_filters()
    } else {
        args.filters.clone()
    };
    let filter = build_filter(&filters)?.context("no latest-extraction filters")?;
    if let Some(manifest) = &args.manifest
        && manifest.exists()
        && !args.overwrite
    {
        bail!(
            "manifest exists: {} (use --overwrite or a new path)",
            manifest.display()
        );
    }
    let latest = discover_latest(&args.maindata)
        .with_context(|| format!("cannot resolve archives under {}", args.maindata.display()))?;
    let selected: Vec<&LatestEntry> = latest
        .iter()
        .filter(|entry| filter_matches(&filter, &entry.path))
        .collect();
    if selected.is_empty() {
        bail!(
            "no live archive entries matched {:?} under {}",
            filters,
            args.maindata.display()
        );
    }
    let mut prepared = Vec::with_capacity(selected.len());
    for entry in selected {
        let safe = SafeRelativePath::parse(&entry.path)
            .with_context(|| format!("refusing unsafe archive entry path {:?}", entry.path))?;
        prepared.push((entry, safe));
    }
    let total_planned: u64 = prepared.iter().map(|(entry, _)| entry.size).sum();

    if args.dry_run {
        let files: Vec<Value> = prepared
            .iter()
            .map(|(entry, safe)| {
                json!({
                    "path": safe.as_slash_string(),
                    "archive": entry.archive,
                    "archive_order": entry.archive_index,
                    "entry_index": entry.entry_index,
                    "size_bytes": entry.size,
                    "stored_size_bytes": entry.stored_size,
                    "offset": entry.offset,
                    "timestamp_unix": if entry.timestamp == 0 { Value::Null } else { json!(entry.timestamp) },
                    "compressed": entry.compressed,
                    "encrypted": entry.encrypted,
                    "memory_resident": entry.memory_resident,
                    "sha256": Value::Null,
                })
            })
            .collect();
        let report = json!({
            "schema": "modtool.latest-extraction.v1",
            "maindata": args.maindata.display().to_string(),
            "filters": filters,
            "dry_run": true,
            "total_files": prepared.len(),
            "total_bytes": total_planned,
            "files": files,
        });
        if args.json {
            println!("{}", serde_json::to_string_pretty(&report)?);
        } else {
            for (entry, safe) in &prepared {
                println!(
                    "would extract {} ({} bytes) <- {} [order {}]",
                    safe.as_slash_string(),
                    entry.size,
                    entry.archive,
                    entry.archive_index
                );
            }
            println!(
                "dry run: {} live winning entries match, {} bytes; nothing written",
                prepared.len(),
                total_planned
            );
        }
        return Ok(());
    }

    fs::create_dir_all(&args.out)
        .with_context(|| format!("cannot create output folder {}", args.out.display()))?;
    let canonical_out = fs::canonicalize(&args.out)
        .with_context(|| format!("cannot resolve output folder {}", args.out.display()))?;
    let mut grouped: BTreeMap<usize, (String, Vec<(usize, PathBuf)>)> = BTreeMap::new();
    let mut planned_entries = Vec::with_capacity(prepared.len());
    for (entry, safe) in prepared {
        let target = canonical_out.join(safe.as_path());
        let parent = target
            .parent()
            .ok_or_else(|| anyhow!("archive entry has no parent folder: {:?}", entry.path))?;
        fs::create_dir_all(parent)
            .with_context(|| format!("cannot create {}", parent.display()))?;
        let canonical_parent = fs::canonicalize(parent)
            .with_context(|| format!("cannot resolve {}", parent.display()))?;
        if !canonical_parent.starts_with(&canonical_out) {
            bail!(
                "refusing archive entry {:?}: resolved parent {} escapes output root {}",
                entry.path,
                canonical_parent.display(),
                canonical_out.display()
            );
        }
        if target.exists() && target.is_dir() {
            bail!(
                "cannot extract {:?}: destination is a directory: {}",
                entry.path,
                target.display()
            );
        }
        if target.exists() && !args.overwrite {
            bail!(
                "destination exists: {} (use --overwrite or a new --out folder)",
                target.display()
            );
        }
        let order = planned_entries.len();
        planned_entries.push((entry, safe, target.clone()));
        grouped
            .entry(entry.archive_index)
            .or_insert_with(|| (entry.archive.clone(), Vec::new()))
            .1
            .push((order, target));
    }

    let mut written: Vec<Option<(u64, String)>> = vec![None; planned_entries.len()];
    let mut total_bytes = 0u64;
    for (archive_index, (archive_name, items)) in grouped {
        let archive_path = args.maindata.join(&archive_name);
        let archive = RdaArchive::open(&archive_path)
            .with_context(|| format!("cannot open {}", archive_path.display()))?;
        let mut reader = archive
            .reader()
            .with_context(|| format!("cannot read {}", archive_path.display()))?;
        for (order, target) in items {
            let entry = planned_entries[order].0;
            debug_assert_eq!(entry.archive_index, archive_index);
            let bytes = reader.read_entry(entry.entry_index).with_context(|| {
                format!(
                    "failed to decode {:?} from {}",
                    entry.path,
                    archive_path.display()
                )
            })?;
            write_output(&target, &bytes, args.overwrite)
                .with_context(|| format!("failed to write {}", target.display()))?;
            total_bytes = total_bytes.saturating_add(bytes.len() as u64);
            written[order] = Some((bytes.len() as u64, sha256_bytes(&bytes)));
        }
    }

    let files: Vec<Value> = planned_entries
        .iter()
        .enumerate()
        .map(|(order, (entry, safe, _))| {
            let (size, sha256) = written[order]
                .as_ref()
                .map(|(size, sha)| (*size, Some(sha.as_str())))
                .unwrap_or((entry.size, None));
            json!({
                "path": safe.as_slash_string(),
                "archive": entry.archive,
                "archive_order": entry.archive_index,
                "entry_index": entry.entry_index,
                "size_bytes": size,
                "stored_size_bytes": entry.stored_size,
                "offset": entry.offset,
                "timestamp_unix": if entry.timestamp == 0 { Value::Null } else { json!(entry.timestamp) },
                "compressed": entry.compressed,
                "encrypted": entry.encrypted,
                "memory_resident": entry.memory_resident,
                "sha256": sha256,
            })
        })
        .collect();
    let report = json!({
        "schema": "modtool.latest-extraction.v1",
        "maindata": args.maindata.display().to_string(),
        "output": canonical_out.display().to_string(),
        "filters": filters,
        "dry_run": false,
        "total_files": planned_entries.len(),
        "total_bytes": total_bytes,
        "files": files,
    });
    if let Some(manifest_path) = &args.manifest {
        let mut json = serde_json::to_vec_pretty(&report)?;
        json.push(b'\n');
        write_output(manifest_path, &json, args.overwrite)
            .with_context(|| format!("cannot write manifest {}", manifest_path.display()))?;
    }
    if args.json {
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        for (entry, safe, _) in &planned_entries {
            println!(
                "{} ({} bytes) <- {} [order {}]",
                safe.as_slash_string(),
                entry.size,
                entry.archive,
                entry.archive_index
            );
        }
        println!(
            "extracted {} live winning entries, {} bytes, from {} archive(s) -> {}",
            planned_entries.len(),
            total_bytes,
            grouped_count(&planned_entries),
            args.out.display()
        );
    }
    Ok(())
}

fn grouped_count(entries: &[(&LatestEntry, SafeRelativePath, PathBuf)]) -> usize {
    let mut archives = std::collections::BTreeSet::new();
    for (entry, _, _) in entries {
        archives.insert(entry.archive_index);
    }
    archives.len()
}
