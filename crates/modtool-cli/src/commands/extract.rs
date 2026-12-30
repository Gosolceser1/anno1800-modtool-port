//! `extract` command handler: safely extract an RDA archive with repeatable
//! glob filters, optional overwrite and a deterministic JSON manifest.

use std::fs;
use std::path::PathBuf;

use anyhow::{Context, Result, anyhow, bail};
use modtool_core::hash::{sha256_bytes, sha256_file};
use modtool_core::path::SafeRelativePath;
use modtool_core::{ExtractionManifest, FormatIdentity, ManifestEntry, SourceIdentity};
use modtool_formats::rda::RdaArchive;

use crate::cli::ExtractArgs;
use crate::support::filter::{build_filter, filter_matches};
use crate::support::output::write_output;

pub(crate) fn run(args: &ExtractArgs) -> Result<()> {
    let archive = RdaArchive::open(&args.file)
        .with_context(|| format!("cannot open RDA archive {}", args.file.display()))?;
    let filter = build_filter(&args.filters)?;
    let selected: Vec<usize> = archive
        .entries()
        .iter()
        .enumerate()
        .filter(|(_, entry)| !entry.is_deleted())
        .filter(|(_, entry)| {
            filter
                .as_ref()
                .is_none_or(|set| filter_matches(set, &entry.path))
        })
        .map(|(index, _)| index)
        .collect();

    if args.dry_run {
        let mut planned = 0u64;
        for &index in &selected {
            let entry = &archive.entries()[index];
            let safe = SafeRelativePath::parse(&entry.path)
                .with_context(|| format!("refusing unsafe archive entry path {:?}", entry.path))?;
            println!(
                "would extract {} ({} bytes) -> {}",
                safe.as_slash_string(),
                entry.size,
                args.out.join(safe.as_path()).display()
            );
            planned += entry.size;
        }
        println!(
            "dry run: {} live entries match, {} uncompressed bytes; nothing written",
            selected.len(),
            planned
        );
        return Ok(());
    }

    fs::create_dir_all(&args.out)
        .with_context(|| format!("cannot create output folder {}", args.out.display()))?;
    let canonical_out = fs::canonicalize(&args.out)
        .with_context(|| format!("cannot resolve output folder {}", args.out.display()))?;

    // Preflight every selected path/destination before reading any payload.
    let mut targets: Vec<(usize, SafeRelativePath, PathBuf)> = Vec::with_capacity(selected.len());
    for &index in &selected {
        let entry = &archive.entries()[index];
        let safe = SafeRelativePath::parse(&entry.path)
            .with_context(|| format!("refusing unsafe archive entry path {:?}", entry.path))?;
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
        targets.push((index, safe, target));
    }

    let mut reader = archive
        .reader()
        .with_context(|| format!("cannot open {} for reading", args.file.display()))?;
    let mut manifest_entries = Vec::with_capacity(targets.len());
    let mut total_bytes = 0u64;
    for (position, (index, safe, target)) in targets.iter().enumerate() {
        let entry = &archive.entries()[*index];
        let bytes = reader
            .read_entry(*index)
            .with_context(|| format!("failed to decode entry {:?}", entry.path))?;
        write_output(target, &bytes, args.overwrite)
            .with_context(|| format!("failed to write {}", target.display()))?;
        total_bytes = total_bytes.saturating_add(bytes.len() as u64);
        manifest_entries.push(ManifestEntry {
            path: safe.as_slash_string(),
            size_bytes: bytes.len() as u64,
            sha256: sha256_bytes(&bytes),
            stored_size_bytes: Some(entry.stored_size),
            data_offset: Some(entry.offset),
            timestamp_unix: if entry.timestamp == 0 {
                None
            } else {
                Some(entry.timestamp)
            },
            flags: entry.manifest_flags(),
        });
        // Keep progress visible for very large archives without introducing
        // an external progress library.
        if targets.len() >= 500 && ((position + 1) % 500 == 0 || position + 1 == targets.len()) {
            eprintln!("extracted {}/{}", position + 1, targets.len());
        }
    }

    if let Some(manifest_path) = &args.manifest {
        let (size_bytes, sha256) = sha256_file(&args.file)
            .with_context(|| format!("cannot hash source archive {}", args.file.display()))?;
        let source = SourceIdentity {
            name: args
                .file
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_else(|| "archive".into()),
            size_bytes,
            sha256,
        };
        let manifest = ExtractionManifest::new(
            source,
            FormatIdentity {
                kind: "rda".into(),
                version: archive.version().as_str().into(),
            },
            manifest_entries,
        );
        let text = manifest.to_json_pretty()?;
        write_output(manifest_path, text.as_bytes(), true)
            .with_context(|| format!("cannot write manifest {}", manifest_path.display()))?;
    }

    println!(
        "extracted {} live entries ({} bytes) to {}",
        targets.len(),
        total_bytes,
        args.out.display()
    );
    if selected.is_empty() {
        println!("no live entries matched the supplied filters");
    }
    if let Some(manifest_path) = &args.manifest {
        println!("manifest: {}", manifest_path.display());
    }
    Ok(())
}
