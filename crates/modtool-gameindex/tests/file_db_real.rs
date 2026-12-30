//! Heavy real-data validation of `maindata/file.db` (589 MB), the VFS index,
//! the manifest of archive-scan winners, virtual `.a7m|member` paths, resident
//! buffers and byte reading. Run with:
//!
//! ```text
//! cargo test -p modtool-gameindex --release --test file_db_real -- --ignored --nocapture
//! ```

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use modtool_gameindex::checksum;
use modtool_gameindex::filedb_index::{FileDbIndex, REFERENCE_MD5, VfsStatus};
use sha2::{Digest, Sha256};

fn maindata_dir() -> Option<PathBuf> {
    let dir = Path::new(r"C:\Program Files (x86)\Steam\steamapps\common\Anno 1800\maindata");
    dir.join("file.db").is_file().then(|| dir.to_path_buf())
}

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for byte in digest {
        use std::fmt::Write;
        let _ = write!(out, "{byte:02x}");
    }
    out
}

#[test]
#[ignore = "heavy: reads the live 589 MB Anno 1800 maindata/file.db and the 21 live winners (402 MB)"]
fn retail_file_db_matches_reference_counts_md5_archive_order_and_manifest() {
    let Some(maindata) = maindata_dir() else {
        eprintln!("skipping real file.db test: Anno 1800 maindata not present");
        return;
    };
    let db_path = maindata.join("file.db");
    let total_start = Instant::now();

    let start = Instant::now();
    let index = FileDbIndex::open(&db_path).unwrap();
    let parse_seconds = start.elapsed().as_secs_f64();
    let stats = index.stats();
    eprintln!(
        "file.db parse: {:.3}s, {} records ({} live, {} tombstones), {} archives, {} resident buffers, {} resident records, {} compressed, {} virtual, {} directories",
        parse_seconds,
        stats.records,
        stats.live_records,
        stats.tombstones,
        stats.archives,
        stats.resident_buffers,
        stats.resident_records,
        stats.compressed_records,
        stats.virtual_records,
        stats.directories
    );
    assert_eq!(stats.file_size, 589_185_296);
    assert_eq!(stats.records, 1_048_916);
    assert_eq!(stats.live_records, 442_067);
    assert_eq!(stats.tombstones, 606_849);
    assert_eq!(stats.resident_records, 5_278);
    assert_eq!(stats.compressed_records, 695);
    assert_eq!(stats.stored_records, 441_372);
    assert_eq!(stats.virtual_records, 695);
    assert_eq!(stats.archives, 38);
    assert_eq!(stats.resident_buffers, 4);
    assert_eq!(stats.directories, 19_163);
    assert_eq!(stats.duplicate_paths, 0);
    assert_eq!(stats.records_without_archive_index, 5_384);
    assert_eq!(stats.records_without_sizes, 32 + 606_849);
    assert_eq!(stats.records_without_position, 35 + 606_849);
    assert_eq!(stats.total_uncompressed_live, 80_587_678_611);
    assert_eq!(stats.walked_nodes, 6_650_773);
    assert_eq!(stats.footer.node_count, 6_650_774);
    assert_eq!(stats.tag_counts.get("ArchiveMap"), Some(&1));
    assert_eq!(stats.tag_counts.get("PathMap"), Some(&19_164));
    assert_eq!(stats.tag_counts.get("FileMap"), Some(&19_164));
    assert_eq!(stats.tag_counts.get("None"), Some(&1_068_121));
    assert_eq!(stats.attribute_counts.get("FileName"), Some(&1_048_916));
    assert_eq!(stats.attribute_counts.get("KEY"), Some(&1_068_155));
    assert_eq!(stats.attribute_counts.get("Position"), Some(&442_032));
    assert_eq!(
        stats.attribute_counts.get("ResidentBufferIndex"),
        Some(&3_412)
    );
    assert_eq!(stats.records_per_archive[0], 5_384);
    assert_eq!(stats.records_per_archive[33], 1_793);

    // Counts, archive order and LastArchiveFile against the reference.
    let validation = index.validate_reference();
    assert!(validation.passed, "{:#?}", validation.checks);
    for check in &validation.checks {
        eprintln!(
            "  check {}: {} ({} == {})",
            check.name,
            if check.passed { "ok" } else { "FAIL" },
            check.actual,
            check.expected
        );
    }
    eprintln!(
        "archives: {:?}",
        index
            .archives()
            .iter()
            .map(|a| a.file_name.as_str())
            .collect::<Vec<_>>()
    );
    assert_eq!(index.last_archive_file(), "maindata/ru_ru0.rda");
    assert!(index.archive_order_matches(&maindata).unwrap());
    assert_eq!(
        index
            .resident_buffers()
            .iter()
            .map(|b| b.size)
            .collect::<Vec<_>>(),
        vec![41_817_526, 52_332_121, 18_036_182, 17_535_987]
    );

    // MD5 of the whole file, reference 4e72cc883480ea26b719089537dd6981.
    let start = Instant::now();
    assert!(index.verify_reference_md5().unwrap());
    let md5_seconds = start.elapsed().as_secs_f64();
    assert_eq!(index.md5().unwrap(), REFERENCE_MD5);
    assert_eq!(checksum::md5_file(&db_path).unwrap(), REFERENCE_MD5);
    eprintln!("MD5: {:.3}s -> {REFERENCE_MD5}", md5_seconds);

    // Exact winners of the 21 files extracted by the archive-scan resolver.
    let manifest_path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/retail-live.manifest.json");
    let manifest: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&manifest_path).unwrap()).unwrap();
    let files = manifest["files"].as_array().unwrap();
    assert_eq!(files.len(), 21);
    let mut total_bytes = 0u64;
    let mut read_seconds = 0.0;
    for file in files {
        let path = file["path"].as_str().unwrap();
        let archive = file["archive"].as_str().unwrap();
        let archive_order = file["archive_order"].as_u64().unwrap() as u32;
        let offset = file["offset"].as_u64().unwrap();
        let size = file["size_bytes"].as_u64().unwrap();
        let stored = file["stored_size_bytes"].as_u64().unwrap();
        let timestamp = file["timestamp_unix"].as_u64().unwrap();
        let sha256 = file["sha256"].as_str().unwrap();
        let live = match index.resolve(path) {
            VfsStatus::Live(entry) => entry,
            other => panic!("{path}: expected live, got {other:?}"),
        };
        assert_eq!(live.archive_index, archive_order, "{path}");
        assert_eq!(
            index.archives()[archive_order as usize].file_name,
            archive,
            "{path}"
        );
        assert_eq!(live.position, offset, "{path}");
        assert_eq!(live.uncompressed_size, size, "{path}");
        assert_eq!(live.compressed_size, stored, "{path}");
        assert_eq!(live.modification_time, timestamp, "{path}");
        assert!(
            !live.is_deleted()
                && !live.is_compressed()
                && !live.is_encrypted()
                && !live.is_resident(),
            "{path}"
        );
        assert!(!file["memory_resident"].as_bool().unwrap());
        let start = Instant::now();
        let bytes = index.read_entry(&maindata, live).unwrap();
        read_seconds += start.elapsed().as_secs_f64();
        assert_eq!(bytes.len() as u64, size, "{path}");
        assert_eq!(sha256_hex(&bytes), sha256, "{path}");
        total_bytes += size;
    }
    assert_eq!(total_bytes, 402_788_958);
    eprintln!(
        "manifest winners: 21/21 agree, {total_bytes} bytes, SHA-256 verified, read+hash {:.2}s",
        read_seconds
    );

    // A specific known winner.
    let assets = index
        .resolve_open("data/config/export/main/asset/assets.xml")
        .unwrap();
    assert_eq!(assets.archive_index, 33);
    assert_eq!(index.archive_name(assets), Some("data33.rda"));
    assert_eq!(assets.position, 306_648);
    assert_eq!(assets.uncompressed_size, 289_292_488);
    assert_eq!(index.resident_entries().count(), 5_278);
    assert_eq!(index.virtual_entries().len(), 695);
    assert_eq!(index.virtual_entries()[0].archive_index, 21);
    assert!(
        matches!(index.resolve("DATA/CONFIG/export/main/asset/ASSETS.XML"), VfsStatus::Live(entry) if entry.position == 306_648)
    );

    // Tombstones resolve as absent for the strict lookup.
    let tombstone = index.deleted_entries().next().unwrap();
    assert!(tombstone.is_deleted());
    assert_eq!(tombstone.flags, 8);
    assert!(matches!(
        index.resolve(&tombstone.path),
        VfsStatus::Deleted(_)
    ));
    assert!(index.resolve_open(&tombstone.path).is_none());
    assert_eq!(index.read_path(&maindata, &tombstone.path).unwrap(), None);
    assert!(!tombstone.has_openable_location());
    eprintln!(
        "sample tombstone: {} (archive {})",
        tombstone.path, tombstone.archive_index
    );

    // 32 live records without a location (zero sizes) are not openable.
    let locationless: Vec<_> = index
        .live_entries()
        .filter(|entry| entry.uncompressed_size == 0)
        .collect();
    assert_eq!(locationless.len(), 32);
    assert!(locationless.iter().all(|entry| entry.compressed_size == 0));
    let locationless = locationless[0];
    assert!(index.resolve_live(&locationless.path).is_some());
    assert!(index.resolve_open(&locationless.path).is_none());
    assert_eq!(
        index.read_path(&maindata, &locationless.path).unwrap(),
        None
    );
    eprintln!("location-less live records: 32, e.g. {}", locationless.path);

    // Virtual `.a7m|member` records: separate index records whose Position is
    // absolute in the outer archive and whose zlib stream starts with 78 01.
    let container =
        "data/dlc01/sessions/islands/pool/moderate_3rdparty06_01/moderate_3rdparty06_01.a7m";
    let container_entry = index.resolve_open(container).unwrap();
    assert_eq!(container_entry.flags, 0);
    assert!(!container_entry.is_virtual());
    assert_eq!(container_entry.position, 1_291_509_660);
    assert_eq!(container_entry.uncompressed_size, 493_984);
    let member = index.resolve_virtual(container, "gamedata.data");
    let member = match member {
        VfsStatus::Live(entry) => entry,
        other => panic!("expected live virtual member, got {other:?}"),
    };
    assert!(member.is_virtual() && member.is_compressed());
    assert_eq!(member.split_virtual(), Some((container, "gamedata.data")));
    assert_eq!(member.position, 1_291_510_452);
    assert_eq!(member.compressed_size, 140_062);
    assert_eq!(member.uncompressed_size, 685_240);
    assert_eq!(member.modification_time, 0);
    let gamedata = index.read_path(&maindata, &member.path).unwrap().unwrap();
    assert_eq!(gamedata.len(), 685_240);
    let rd3d_path = format!("{container}|rd3d.data");
    let rd3d = index.read_path(&maindata, &rd3d_path).unwrap().unwrap();
    assert_eq!(rd3d.len(), 1_334_376);
    eprintln!(
        "virtual member read: {} -> gamedata {} B, rd3d {} B",
        member.path,
        gamedata.len(),
        rd3d.len()
    );
    // The largest compressed member (reference: dlc12 19,622,197 B packed).
    let largest = index
        .live_entries()
        .filter(|entry| entry.is_compressed())
        .max_by_key(|entry| entry.compressed_size)
        .unwrap();
    eprintln!(
        "largest compressed member: {} archive {} pos {} csize {} usize {}",
        largest.path,
        largest.archive_index,
        largest.position,
        largest.compressed_size,
        largest.uncompressed_size
    );
    assert_eq!(largest.compressed_size, 19_622_197);
    assert!(largest.path.contains("colony01_c_01.a7m|rd3d.data"));
    let largest_bytes = index.read_entry(&maindata, largest).unwrap();
    assert_eq!(largest_bytes.len() as u64, largest.uncompressed_size);

    // Resident buffers: 5,278 records; read examples from all four families.
    // `ResidentBufferIndex` omitted means buffer 0 (1,866 `.cfg` records);
    // explicit indices select buffers 1 (`.bfg`), 2 (`.ifo`) and 3 (`.fc`).
    type ResidentExample<'a> = (&'a str, Option<u32>, u64, u64, &'a [u8]);
    let resident_examples: [ResidentExample<'_>; 3] = [
        (
            "data/graphics/buildings/3rd_party/3rd_party_01/3rd_party_01.cfg",
            None,
            0,
            5_801,
            b"<Config".as_slice(),
        ),
        (
            "data/graphics/vehicle/colony_ship/colony_ship.bfg",
            Some(1),
            49_928_327,
            95_924,
            b"",
        ),
        (
            "data/graphics/buildings/3rd_party/3rd_party_07_kontor/3rd_party_07_platform_01.fc",
            Some(3),
            0,
            362_244,
            b"",
        ),
    ];
    for (path, buffer, position, size, prefix) in resident_examples {
        let entry = index.resolve_live(path).unwrap();
        assert!(entry.is_resident(), "{path}");
        assert_eq!(entry.resident_buffer_index, buffer, "{path}");
        assert_eq!(entry.position, position, "{path}");
        assert_eq!(entry.uncompressed_size, size, "{path}");
        let bytes = index.read_entry(&maindata, entry).unwrap();
        assert_eq!(bytes.len() as u64, size, "{path}");
        if !prefix.is_empty() {
            assert!(
                bytes.starts_with(prefix),
                "{path}: {:?}",
                &bytes[..16.min(bytes.len())]
            );
        }
        eprintln!(
            "resident read: {path} buffer {} pos {position} -> {} B",
            buffer.unwrap_or(0),
            bytes.len()
        );
    }

    // Prefix and glob enumeration.
    let asset_dir = index.live_entries_with_prefix("data/config/export/main/asset/");
    let names: BTreeSet<&str> = asset_dir
        .iter()
        .map(|e| e.path.rsplit('/').next().unwrap())
        .collect();
    for expected in [
        "assets.xml",
        "templates.xml",
        "properties.xml",
        "datasets.xml",
    ] {
        assert!(
            names.contains(expected),
            "{expected} missing from {names:?}"
        );
    }
    let globbed = index
        .glob_live("data/config/export/main/asset/*.xml")
        .unwrap();
    assert!(
        globbed
            .iter()
            .any(|e| e.path == "data/config/export/main/asset/assets.xml")
    );
    let scenarios = index
        .glob_live("data/dlc1*/**/config/export/main/asset/assets.xml")
        .unwrap();
    assert_eq!(
        scenarios.len(),
        3,
        "{:?}",
        scenarios.iter().map(|e| &e.path).collect::<Vec<_>>()
    );
    assert!(
        index
            .glob_live("data/eoy21/**/assets.xml")
            .unwrap()
            .iter()
            .any(|e| e.path.starts_with("data/eoy21/"))
    );

    eprintln!(
        "total real file.db validation: {:.2}s",
        total_start.elapsed().as_secs_f64()
    );
}
