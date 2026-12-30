//! `inspect` command handler: render RDA archive or FileDB document metadata
//! as JSON or human-readable text.

use std::fs::{self, File};
use std::io::Read;
use std::path::Path;

use anyhow::{Context, Result};
use modtool_formats::filedb::{FileDbDocument, FileDbSummary};
use modtool_formats::rda::{RdaArchive, RdaEntry};
use serde_json::{Map, Value, json};

use crate::cli::InspectArgs;

pub(crate) fn run(args: &InspectArgs) -> Result<()> {
    let path = &args.file;
    let mut head = [0u8; 2];
    let mut file = File::open(path).with_context(|| format!("cannot open {}", path.display()))?;
    let n = file
        .read(&mut head)
        .with_context(|| format!("cannot read {}", path.display()))?;
    let looks_like_rda = n == 2 && head[0] == b'R' && (head[1] == 0 || head[1] == b'e');

    if looks_like_rda {
        let archive = RdaArchive::open(path)
            .with_context(|| format!("cannot inspect RDA archive {}", path.display()))?;
        if args.json {
            println!(
                "{}",
                serde_json::to_string_pretty(&rda_report(path, &archive))?
            );
        } else {
            print_rda_human(path, &archive);
        }
        return Ok(());
    }

    let bytes = fs::read(path).with_context(|| format!("cannot read {}", path.display()))?;
    let document = FileDbDocument::parse(&bytes).with_context(|| {
        format!(
            "{} is neither an RDA archive nor a readable FileDB v1 document",
            path.display()
        )
    })?;
    let summary = document.summary();
    if args.json {
        println!(
            "{}",
            serde_json::to_string_pretty(&filedb_report(path, &summary))?
        );
    } else {
        print_filedb_human(path, &summary);
    }
    Ok(())
}

fn rda_report(path: &Path, archive: &RdaArchive) -> Value {
    let blocks: Vec<Value> = archive
        .blocks()
        .iter()
        .map(|block| {
            let mut value = json!({
                "index": block.index,
                "offset": block.offset,
                "flags": block.flags,
                "compressed": block.is_compressed(),
                "encrypted": block.is_encrypted(),
                "memory_resident": block.is_memory_resident(),
                "deleted": block.is_deleted(),
                "file_count": block.file_count,
                "directory_stored_size": block.directory_stored_size,
                "directory_size": block.directory_size,
                "next_block": block.next_block,
            });
            if let Some(piece) = &block.piece {
                value["piece"] = json!({
                    "offset": piece.offset,
                    "stored_size": piece.stored_size,
                    "size": piece.size,
                });
            }
            value
        })
        .collect();
    let entries: Vec<Value> = archive
        .entries()
        .iter()
        .map(|entry| {
            json!({
                "block_index": entry.block_index,
                "path": entry.path,
                "offset": entry.offset,
                "stored_size_bytes": entry.stored_size,
                "size_bytes": entry.size,
                "timestamp_unix": if entry.timestamp == 0 { Value::Null } else { json!(entry.timestamp) },
                "unknown": entry.unknown,
                "flags": flags_json(entry.flags),
            })
        })
        .collect();
    let live = archive
        .entries()
        .iter()
        .filter(|entry| !entry.is_deleted())
        .count();
    let total_stored: u64 = archive
        .entries()
        .iter()
        .filter(|entry| !entry.is_deleted())
        .map(|entry| entry.stored_size)
        .sum();
    let total_size: u64 = archive
        .entries()
        .iter()
        .filter(|entry| !entry.is_deleted())
        .map(|entry| entry.size)
        .sum();
    json!({
        "format": "rda",
        "path": path.display().to_string(),
        "version": archive.version().as_str(),
        "file_size": archive.file_size(),
        "first_block": archive.first_block(),
        "block_count": archive.blocks().len(),
        "entry_count": archive.entries().len(),
        "live_entry_count": live,
        "deleted_entry_count": archive.entries().len() - live,
        "total_stored_bytes": total_stored,
        "total_uncompressed_bytes": total_size,
        "blocks": blocks,
        "entries": entries,
    })
}

fn flags_json(flags: u32) -> Value {
    json!({
        "compressed": flags & 1 != 0,
        "encrypted": flags & 2 != 0,
        "memory_resident": flags & 4 != 0,
        "deleted": flags & 8 != 0,
    })
}

fn print_rda_human(path: &Path, archive: &RdaArchive) {
    let live = archive.live_entry_count();
    let deleted = archive.entries().len() - live;
    println!("RDA v{} archive: {}", archive.version(), path.display());
    println!(
        "  {} bytes, {} block(s), {} entries ({} live, {} deleted)",
        archive.file_size(),
        archive.blocks().len(),
        archive.entries().len(),
        live,
        deleted
    );
    let shown_blocks: Vec<_> = if archive.blocks().len() <= 12 {
        archive.blocks().iter().collect()
    } else {
        archive
            .blocks()
            .iter()
            .take(5)
            .chain(archive.blocks().iter().skip(archive.blocks().len() - 2))
            .collect()
    };
    for (position, block) in shown_blocks.iter().enumerate() {
        if archive.blocks().len() > 12 && position == 5 {
            println!("  ... {} more blocks ...", archive.blocks().len() - 7);
        }
        let kind = if block.is_deleted() {
            "deleted"
        } else if block.is_memory_resident() {
            "memory-resident"
        } else {
            "on-disk"
        };
        println!(
            "  block {:>4} at {:#x}: flags={:#x} [{}] entries={} directory={} stored / {} bytes{}",
            block.index,
            block.offset,
            block.flags,
            kind,
            block.file_count,
            block.directory_stored_size,
            block.directory_size,
            if let Some(piece) = &block.piece {
                format!(
                    " (piece {} stored / {} unpacked)",
                    piece.stored_size, piece.size
                )
            } else {
                String::new()
            }
        );
    }
    let shown_entries: Vec<&RdaEntry> = archive
        .entries()
        .iter()
        .filter(|entry| !entry.is_deleted())
        .take(20)
        .collect();
    if !shown_entries.is_empty() {
        println!("  live entries (first {} shown):", shown_entries.len());
        for entry in shown_entries {
            println!(
                "    {:<12} stored={:<10} size={:<10} {}",
                format!("[{}]", entry.flags),
                entry.stored_size,
                entry.size,
                entry.path
            );
        }
        if live > 20 {
            println!("    ... {} more live entries ...", live - 20);
        }
    }
}

fn filedb_report(path: &Path, summary: &FileDbSummary) -> Value {
    let mut map = Map::new();
    map.insert("path".into(), json!(path.display().to_string()));
    map.insert("format".into(), json!("filedb"));
    if let Value::Object(summary) = serde_json::to_value(summary).unwrap_or(Value::Null) {
        for (key, value) in summary {
            map.insert(key, value);
        }
    }
    Value::Object(map)
}

fn print_filedb_human(path: &Path, summary: &FileDbSummary) {
    println!(
        "FileDB v{} document: {} ({} bytes)",
        summary.version,
        path.display(),
        summary.file_size
    );
    println!(
        "  roots: {}{}",
        summary.root_tags.join(", "),
        if summary.root_tags.is_empty() {
            "<none>"
        } else {
            ""
        }
    );
    println!(
        "  nodes: {} ({} tags, {} attributes); dictionaries: {} tags, {} attributes",
        summary.node_count,
        summary.tag_count,
        summary.attribute_count,
        summary.tag_dictionary_entries,
        summary.attribute_dictionary_entries
    );
    if !summary.top_level_tags.is_empty() {
        println!("  first-level tags: {}", summary.top_level_tags.join(", "));
    }
}
