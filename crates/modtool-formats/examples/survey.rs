//! Read-only survey of every `.rda` in a directory (normally Anno 1800 `maindata`).
//!
//! Usage:
//!   cargo run --release -p modtool-formats --example survey -- "<game>/maindata"
//!
//! It parses directory metadata only; file payloads are not read or written.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use modtool_formats::rda::{
    FLAG_COMPRESSED, FLAG_DELETED, FLAG_ENCRYPTED, FLAG_MEMORY_RESIDENT, RdaArchive,
};

fn main() {
    let Some(dir) = env::args_os().nth(1).map(PathBuf::from) else {
        eprintln!("usage: survey <maindata-directory>");
        std::process::exit(2);
    };
    if let Err(error) = run(&dir) {
        eprintln!("error: {error}");
        std::process::exit(1);
    }
}

fn run(dir: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let mut paths: Vec<PathBuf> = fs::read_dir(dir)?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .and_then(|value| value.to_str())
                .is_some_and(|value| value.eq_ignore_ascii_case("rda"))
        })
        .collect();
    paths.sort();

    println!(
        "archive\tstatus\tfile_bytes\tblocks\tentries\tlive\tdeleted_entries\tcompressed_blocks\tmemory_resident_blocks\tdeleted_blocks\tencrypted_blocks\tuncompressed_bytes"
    );
    let mut total_files = 0usize;
    let mut total_blocks = 0usize;
    let mut total_entries = 0usize;
    let mut total_live = 0usize;
    let mut total_deleted_entries = 0usize;
    let mut total_compressed_blocks = 0usize;
    let mut total_memory_blocks = 0usize;
    let mut total_deleted_blocks = 0usize;
    let mut total_encrypted_blocks = 0usize;
    let mut total_bytes = 0u64;
    let mut ok = 0usize;

    for path in &paths {
        total_files += 1;
        let name = path
            .file_name()
            .map(|value| value.to_string_lossy().into_owned())
            .unwrap_or_default();
        match RdaArchive::open(path) {
            Ok(archive) => {
                ok += 1;
                let blocks = archive.blocks();
                let compressed_blocks = blocks
                    .iter()
                    .filter(|block| block.flags & FLAG_COMPRESSED != 0)
                    .count();
                let memory_blocks = blocks
                    .iter()
                    .filter(|block| block.flags & FLAG_MEMORY_RESIDENT != 0)
                    .count();
                let deleted_blocks = blocks
                    .iter()
                    .filter(|block| block.flags & FLAG_DELETED != 0)
                    .count();
                let encrypted_blocks = blocks
                    .iter()
                    .filter(|block| block.flags & FLAG_ENCRYPTED != 0)
                    .count();
                let entries = archive.entries();
                let live = entries.iter().filter(|entry| !entry.is_deleted()).count();
                let deleted_entries = entries.len() - live;
                let uncompressed: u64 = entries
                    .iter()
                    .filter(|entry| !entry.is_deleted())
                    .map(|entry| entry.size)
                    .sum();
                println!(
                    "{name}\tok\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                    archive.file_size(),
                    blocks.len(),
                    entries.len(),
                    live,
                    deleted_entries,
                    compressed_blocks,
                    memory_blocks,
                    deleted_blocks,
                    encrypted_blocks,
                    uncompressed
                );
                total_blocks += blocks.len();
                total_entries += entries.len();
                total_live += live;
                total_deleted_entries += deleted_entries;
                total_compressed_blocks += compressed_blocks;
                total_memory_blocks += memory_blocks;
                total_deleted_blocks += deleted_blocks;
                total_encrypted_blocks += encrypted_blocks;
                total_bytes += archive.file_size();
            }
            Err(error) => println!("{name}\tERROR\t\t\t\t\t\t\t\t\t\t{error}"),
        }
    }

    println!();
    println!("archives total={total_files} ok={ok}");
    println!(
        "blocks total={total_blocks} compressed={total_compressed_blocks} memory_resident={total_memory_blocks} deleted={total_deleted_blocks} encrypted={total_encrypted_blocks}"
    );
    println!("entries total={total_entries} live={total_live} deleted={total_deleted_entries}");
    println!("archive bytes total={total_bytes}");
    Ok(())
}
