//! Synthetic FileDB v3 `file.db` fixture: grammar, VFS resolution, virtual
//! `.a7m|member` paths, resident buffers, tombstones, XOR and byte reading.

use std::io::Write;
use std::path::Path;

use flate2::Compression;
use flate2::write::ZlibEncoder;
use modtool_formats::rda::decrypt_lcg;
use modtool_gameindex::{FileDbIndex, IndexError, VfsStatus};
use tempfile::tempdir;

// Tag ids as in the shipped 1800 document (resolved by name from the dict).
const T_ARCHIVE_MAP: u16 = 2;
const T_FILE_TREE: u16 = 3;
const T_PATH_MAP: u16 = 4;
const T_FILE_MAP: u16 = 5;
const T_ARCHIVE_FILES: u16 = 6;
const T_RESIDENT_BUFFERS: u16 = 7;
const T_NONE: u16 = 1;

// Attribute ids as in the shipped 1800 document.
const A_FILE_NAME: u16 = 0x8001;
const A_ARCHIVE_FILE_INDEX: u16 = 0x8002;
const A_FLAGS: u16 = 0x8003;
const A_POSITION: u16 = 0x8004;
const A_COMPRESSED_SIZE: u16 = 0x8005;
const A_UNCOMPRESSED_SIZE: u16 = 0x8006;
const A_MODIFICATION_TIME: u16 = 0x8007;
const A_RESIDENT_BUFFER_INDEX: u16 = 0x8008;
const A_LAST_ARCHIVE_FILE: u16 = 0x8009;
const A_SIZE: u16 = 0x800a;
const A_BUFFER: u16 = 0x800b;
const A_KEY: u16 = 0x8000;

fn utf16(text: &str) -> Vec<u8> {
    text.encode_utf16().flat_map(u16::to_le_bytes).collect()
}

struct Fixture {
    bytes: Vec<u8>,
    nodes: u32,
}

impl Fixture {
    fn new() -> Self {
        Self {
            bytes: Vec::new(),
            nodes: 0,
        }
    }

    fn raw_chunk(&mut self, id: u16, payload: &[u8]) {
        self.bytes
            .extend_from_slice(&(payload.len() as u32).to_le_bytes());
        self.bytes.extend_from_slice(&u32::from(id).to_le_bytes());
        self.bytes.extend_from_slice(payload);
        while self.bytes.len() % 8 != 0 {
            self.bytes.push(0);
        }
    }

    fn chunk(&mut self, id: u16, payload: &[u8]) {
        self.nodes += 1;
        self.raw_chunk(id, payload);
    }

    fn tag(&mut self, id: u16) {
        self.chunk(id, &[]);
    }

    fn end(&mut self) {
        self.raw_chunk(0, &[]);
    }

    fn attr(&mut self, id: u16, payload: &[u8]) {
        self.chunk(id, payload);
    }

    fn attr_u32(&mut self, id: u16, value: u32) {
        self.attr(id, &value.to_le_bytes());
    }

    fn attr_u64(&mut self, id: u16, value: u64) {
        self.attr(id, &value.to_le_bytes());
    }

    fn attr_str(&mut self, id: u16, value: &str) {
        self.attr(id, &utf16(value));
    }

    fn key(&mut self, value: &str) {
        self.attr(A_KEY, &utf16(value));
    }

    fn key_bytes(&mut self, value: &[u8]) {
        self.attr(A_KEY, value);
    }

    #[allow(clippy::too_many_arguments)]
    fn record(
        &mut self,
        key: &str,
        file_name: &str,
        archive_index: Option<u32>,
        position: Option<u64>,
        compressed_size: Option<u64>,
        uncompressed_size: Option<u64>,
        modification_time: Option<u64>,
        flags: Option<u32>,
        resident_buffer_index: Option<u32>,
    ) {
        self.key(key);
        self.tag(T_NONE);
        self.attr_str(A_FILE_NAME, file_name);
        if let Some(value) = archive_index {
            self.attr_u32(A_ARCHIVE_FILE_INDEX, value);
        }
        if let Some(value) = flags {
            self.attr_u32(A_FLAGS, value);
        }
        if let Some(value) = position {
            self.attr_u64(A_POSITION, value);
        }
        if let Some(value) = compressed_size {
            self.attr_u64(A_COMPRESSED_SIZE, value);
        }
        if let Some(value) = uncompressed_size {
            self.attr_u64(A_UNCOMPRESSED_SIZE, value);
        }
        if let Some(value) = modification_time {
            self.attr_u64(A_MODIFICATION_TIME, value);
        }
        if let Some(value) = resident_buffer_index {
            self.attr_u32(A_RESIDENT_BUFFER_INDEX, value);
        }
        self.end();
    }

    fn archive_entry(&mut self, name: &str) {
        self.tag(T_NONE);
        self.key(name);
        self.key_bytes(&[0x00]);
        self.end();
    }

    fn finish(mut self) -> (Vec<u8>, u32) {
        let node_count = self.nodes + 1;
        let tag_table_offset = self.bytes.len() as u32;
        // Tag dictionary: count, u16 ids, NUL names, padded to 8.
        self.bytes.extend_from_slice(&6u32.to_le_bytes());
        for id in [2u16, 3, 6, 4, 5, 7] {
            self.bytes.extend_from_slice(&id.to_le_bytes());
        }
        for name in [
            "ArchiveMap",
            "FileTree",
            "ArchiveFiles",
            "PathMap",
            "FileMap",
            "ResidentBuffers",
        ] {
            self.bytes.extend_from_slice(name.as_bytes());
            self.bytes.push(0);
        }
        while self.bytes.len() % 8 != 0 {
            self.bytes.push(0);
        }
        let attribute_table_offset = self.bytes.len() as u32;
        self.bytes.extend_from_slice(&11u32.to_le_bytes());
        for id in [
            A_FILE_NAME,
            A_ARCHIVE_FILE_INDEX,
            A_MODIFICATION_TIME,
            A_FLAGS,
            A_POSITION,
            A_UNCOMPRESSED_SIZE,
            A_RESIDENT_BUFFER_INDEX,
            A_COMPRESSED_SIZE,
            A_LAST_ARCHIVE_FILE,
            A_SIZE,
            A_BUFFER,
        ] {
            self.bytes.extend_from_slice(&id.to_le_bytes());
        }
        for name in [
            "FileName",
            "ArchiveFileIndex",
            "ModificationTime",
            "Flags",
            "Position",
            "UncompressedSize",
            "ResidentBufferIndex",
            "CompressedSize",
            "LastArchiveFile",
            "Size",
            "Buffer",
        ] {
            self.bytes.extend_from_slice(name.as_bytes());
            self.bytes.push(0);
        }
        while self.bytes.len() % 8 != 0 {
            self.bytes.push(0);
        }
        self.bytes.extend_from_slice(&0u32.to_le_bytes());
        self.bytes.extend_from_slice(&node_count.to_le_bytes());
        self.bytes
            .extend_from_slice(&tag_table_offset.to_le_bytes());
        self.bytes
            .extend_from_slice(&attribute_table_offset.to_le_bytes());
        self.bytes.extend_from_slice(&8u32.to_le_bytes());
        self.bytes.extend_from_slice(&(-3i32).to_le_bytes());
        (self.bytes, node_count)
    }
}

const RESIDENT: &[u8] = b"0123abcdef";
const PLAIN: &[u8] = b"hello";
const ROOT: &[u8] = b"root";
const CONTAINER: &[u8] = b"RDA!";
const MEMBER: &[u8] = b"gamedata-bytes";

fn build_fixture() -> Vec<u8> {
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::fast());
    encoder.write_all(MEMBER).unwrap();
    let compressed = encoder.finish().unwrap();
    assert_eq!(&compressed[..2], &[0x78, 0x01], "engine zlib header 78 01");

    let mut xor_bytes = b"abcd".to_vec();
    decrypt_lcg(&mut xor_bytes, 0x71c7_1c71);

    let mut fx = Fixture::new();
    fx.tag(T_ARCHIVE_MAP);
    fx.tag(T_FILE_TREE);
    fx.tag(T_PATH_MAP);
    fx.key("data");
    fx.tag(T_NONE);
    fx.tag(T_PATH_MAP);
    fx.key("config");
    fx.tag(T_NONE);
    fx.tag(T_PATH_MAP);
    fx.end();
    fx.tag(T_FILE_MAP);
    fx.record(
        "one.txt",
        "data/config/one.txt",
        Some(1),
        Some(100),
        Some(PLAIN.len() as u64),
        Some(PLAIN.len() as u64),
        Some(1_700_000_000),
        None,
        None,
    );
    fx.record(
        "removed.txt",
        "data/config/removed.txt",
        Some(1),
        None,
        None,
        None,
        None,
        Some(8),
        None,
    );
    fx.record(
        "resident.cfg",
        "data/config/resident.cfg",
        None,
        Some(4),
        Some(6),
        Some(6),
        Some(1_700_000_001),
        Some(4),
        Some(0),
    );
    fx.end(); // FileMap
    fx.end(); // None body

    fx.key("pack");
    fx.tag(T_NONE);
    fx.tag(T_PATH_MAP);
    fx.end();
    fx.tag(T_FILE_MAP);
    fx.record(
        "thing.a7m",
        "data/pack/thing.a7m",
        Some(1),
        Some(150),
        Some(CONTAINER.len() as u64),
        Some(CONTAINER.len() as u64),
        Some(1_700_000_002),
        None,
        None,
    );
    fx.record(
        "thing.a7m|gamedata.data",
        "data/pack/thing.a7m|gamedata.data",
        Some(1),
        Some(200),
        Some(compressed.len() as u64),
        Some(MEMBER.len() as u64),
        None,
        Some(1),
        None,
    );
    fx.end(); // FileMap
    fx.end(); // None body

    fx.end(); // PathMap of data
    fx.tag(T_FILE_MAP);
    fx.end();
    fx.end(); // None body of data
    fx.end(); // PathMap root

    fx.tag(T_FILE_MAP);
    fx.record(
        "root.txt",
        "root.txt",
        None,
        Some(10),
        Some(ROOT.len() as u64),
        Some(ROOT.len() as u64),
        Some(1_700_000_003),
        None,
        None,
    );
    fx.record(
        "xor.txt",
        "xor.txt",
        None,
        Some(40),
        Some(4),
        Some(4),
        Some(1_700_000_004),
        Some(2),
        None,
    );
    fx.end(); // root FileMap
    fx.end(); // FileTree

    fx.tag(T_ARCHIVE_FILES);
    fx.archive_entry("maindata/data0.rda");
    fx.archive_entry("maindata/data1.rda");
    fx.end();
    fx.attr_str(A_LAST_ARCHIVE_FILE, "maindata/data1.rda");

    fx.tag(T_RESIDENT_BUFFERS);
    fx.tag(T_NONE);
    fx.attr_u32(A_SIZE, RESIDENT.len() as u32);
    fx.attr(A_BUFFER, RESIDENT);
    fx.end();
    fx.end();

    fx.end(); // ArchiveMap
    fx.end(); // root
    fx.finish().0
}

fn write_archives(dir: &Path, fixture: &[u8]) {
    // The compressed member's position/size are independent of this fixture's
    // own bytes; recreate the same stream for the archive file.
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::fast());
    encoder.write_all(MEMBER).unwrap();
    let compressed = encoder.finish().unwrap();
    let mut xor_bytes = b"abcd".to_vec();
    decrypt_lcg(&mut xor_bytes, 0x71c7_1c71);

    let mut data0 = vec![0u8; 64];
    data0[10..10 + ROOT.len()].copy_from_slice(ROOT);
    data0[40..40 + xor_bytes.len()].copy_from_slice(&xor_bytes);
    std::fs::write(dir.join("data0.rda"), &data0).unwrap();

    let mut data1 = vec![0u8; 300];
    data1[100..100 + PLAIN.len()].copy_from_slice(PLAIN);
    data1[150..150 + CONTAINER.len()].copy_from_slice(CONTAINER);
    data1[200..200 + compressed.len()].copy_from_slice(&compressed);
    std::fs::write(dir.join("data1.rda"), &data1).unwrap();
    let _ = fixture;
}

#[test]
fn parses_tree_and_exposes_records() {
    let bytes = build_fixture();
    let index = FileDbIndex::parse(&bytes).unwrap();
    let stats = index.stats();
    assert_eq!(stats.records, 7);
    assert_eq!(stats.live_records, 6);
    assert_eq!(stats.tombstones, 1);
    assert_eq!(stats.resident_records, 1);
    assert_eq!(stats.compressed_records, 1);
    assert_eq!(stats.stored_records, 5);
    assert_eq!(stats.virtual_records, 1);
    assert_eq!(stats.archives, 2);
    assert_eq!(stats.resident_buffers, 1);
    assert_eq!(stats.resident_buffer_bytes, RESIDENT.len() as u64);
    // Every KEY directory entry counts: data, data/config, data/pack.
    assert_eq!(stats.directories, 3);
    assert_eq!(stats.duplicate_paths, 0);
    assert_eq!(stats.records_without_archive_index, 3);
    assert_eq!(stats.records_without_position, 1);
    assert_eq!(stats.records_without_sizes, 1);
    assert_eq!(
        stats.total_uncompressed_live,
        PLAIN.len() as u64 // 5
            + 6 // resident.cfg record size
            + CONTAINER.len() as u64 // 4
            + MEMBER.len() as u64 // 14
            + ROOT.len() as u64 // 4
            + 4 // xor.txt
    );
    assert_eq!(stats.footer.sentinel, -3);
    assert_eq!(stats.footer.eight, 8);
    assert_eq!(stats.footer.node_count, stats.walked_nodes as u32 + 1);
    assert_eq!(index.last_archive_file(), "maindata/data1.rda");
    assert_eq!(
        index
            .archives()
            .iter()
            .map(|a| a.file_name.as_str())
            .collect::<Vec<_>>(),
        vec!["data0.rda", "data1.rda"]
    );
    assert_eq!(index.archives()[0].path, "maindata/data0.rda");
    assert_eq!(index.archives()[0].marker, vec![0x00]);
    assert_eq!(index.resident_buffers()[0].size, RESIDENT.len() as u32);

    // Tree order: depth-first, files sorted inside each directory, root last.
    let paths: Vec<&str> = index.entries().map(|e| e.path.as_str()).collect();
    assert_eq!(
        paths,
        vec![
            "data/config/one.txt",
            "data/config/removed.txt",
            "data/config/resident.cfg",
            "data/pack/thing.a7m",
            "data/pack/thing.a7m|gamedata.data",
            "root.txt",
            "xor.txt",
        ]
    );
    let resident = index.resolve_entry("data/config/resident.cfg").unwrap();
    assert!(resident.is_resident());
    assert_eq!(
        resident.archive_index, 0,
        "omitted ArchiveFileIndex means archive 0"
    );
    assert_eq!(resident.resident_buffer_index, Some(0));
    assert_eq!(resident.resident_buffer_index_effective(), 0);
    assert_eq!(resident.position, 4);
    assert_eq!(index.archive_name(resident), Some("data0.rda"));
    let one = index.resolve_entry("data/config/one.txt").unwrap();
    assert_eq!(index.archive_name(one), Some("data1.rda"));
    assert_eq!(index.resident_entries().count(), 1);
    let virtual_entries = index.virtual_entries();
    assert_eq!(virtual_entries.len(), 1);
    assert_eq!(virtual_entries[0].path, "data/pack/thing.a7m|gamedata.data");
    let tombstone = index.resolve_entry("data/config/removed.txt").unwrap();
    assert!(tombstone.is_deleted());
    assert!(tombstone.attribute_mask & modtool_gameindex::filedb_index::attr_mask::POSITION == 0);
}

#[test]
fn resolves_vfs_paths_case_insensitively_and_virtual_members() {
    let index = FileDbIndex::parse(&build_fixture()).unwrap();
    assert!(matches!(
        index.resolve("DATA\\Config\\One.TXT"),
        VfsStatus::Live(entry) if entry.path == "data/config/one.txt"
    ));
    assert!(matches!(
        index.resolve("data/config/removed.txt"),
        VfsStatus::Deleted(_)
    ));
    assert_eq!(index.resolve("data/config/nope.txt"), VfsStatus::Absent);
    assert!(index.resolve_live("data/config/removed.txt").is_none());
    assert!(index.resolve_open("data/config/removed.txt").is_none());
    assert!(index.resolve_open("root.txt").is_some());
    assert!(matches!(
        index.resolve_virtual("data/pack/thing.a7m", "gamedata.data"),
        VfsStatus::Live(entry) if entry.is_virtual() && entry.split_virtual() == Some(("data/pack/thing.a7m", "gamedata.data"))
    ));
    assert!(matches!(
        index.resolve_virtual("data/pack/thing.a7m|", "gamedata.data"),
        VfsStatus::Live(_)
    ));
    // A tombstone and a location-less record are both absent from strict lookup.
    let live: Vec<&str> = index
        .live_entries_with_prefix("data/")
        .iter()
        .map(|e| e.path.as_str())
        .collect();
    assert_eq!(
        live,
        vec![
            "data/config/one.txt",
            "data/config/resident.cfg",
            "data/pack/thing.a7m",
            "data/pack/thing.a7m|gamedata.data",
        ]
    );
    let all: Vec<&str> = index
        .entries_with_prefix("data/config/")
        .iter()
        .map(|e| e.path.as_str())
        .collect();
    assert_eq!(
        all,
        vec![
            "data/config/one.txt",
            "data/config/removed.txt",
            "data/config/resident.cfg"
        ]
    );
    let globbed: Vec<&str> = index
        .glob_live("data/**/*.txt")
        .unwrap()
        .iter()
        .map(|e| e.path.as_str())
        .collect();
    assert_eq!(globbed, vec!["data/config/one.txt"]);
    let globbed: Vec<&str> = index
        .glob_live("**/*.a7m*")
        .unwrap()
        .iter()
        .map(|e| e.path.as_str())
        .collect();
    assert_eq!(
        globbed,
        vec!["data/pack/thing.a7m", "data/pack/thing.a7m|gamedata.data"]
    );
    assert!(
        index
            .glob_live("[")
            .unwrap_err()
            .to_string()
            .contains("invalid glob")
    );
}

#[test]
fn reads_stored_compressed_resident_and_xor_bytes() {
    let dir = tempdir().unwrap();
    let bytes = build_fixture();
    write_archives(dir.path(), &bytes);
    let index = FileDbIndex::parse(&bytes).unwrap();

    assert_eq!(
        index
            .read_path(dir.path(), "data/config/one.txt")
            .unwrap()
            .unwrap(),
        PLAIN
    );
    assert_eq!(
        index.read_path(dir.path(), "root.txt").unwrap().unwrap(),
        ROOT
    );
    assert_eq!(
        index
            .read_path(dir.path(), "data/config/resident.cfg")
            .unwrap()
            .unwrap(),
        &RESIDENT[4..]
    );
    // Virtual member: position is absolute in the outer archive, zlib 78 01.
    assert_eq!(
        index
            .read_path(dir.path(), "data/pack/thing.a7m|gamedata.data")
            .unwrap()
            .unwrap(),
        MEMBER
    );
    assert_eq!(
        index
            .read_path(dir.path(), "data/pack/thing.a7m")
            .unwrap()
            .unwrap(),
        CONTAINER
    );
    // Flags & 2: XOR LCG stream after the read.
    assert_eq!(
        index.read_path(dir.path(), "xor.txt").unwrap().unwrap(),
        b"abcd"
    );
    // Tombstones and strict lookup.
    assert_eq!(
        index
            .read_path(dir.path(), "data/config/removed.txt")
            .unwrap(),
        None
    );
    let tombstone = index.resolve_entry("data/config/removed.txt").unwrap();
    assert!(matches!(
        index.read_entry(dir.path(), tombstone),
        Err(IndexError::Deleted { .. })
    ));
    // Archive order against the recovered game order.
    assert!(index.archive_order_matches(dir.path()).unwrap());
    // A memory-parsed index has no source file for MD5 / file-backed resident reads.
    assert!(matches!(index.md5(), Err(IndexError::NoSourcePath)));
}

#[test]
fn rejects_malformed_documents() {
    let bytes = build_fixture();
    // Wrong sentinel/version.
    let mut bad = bytes.clone();
    let last = bad.len() - 4;
    bad[last..].copy_from_slice(&(-2i32).to_le_bytes());
    assert!(
        FileDbIndex::parse(&bad)
            .unwrap_err()
            .to_string()
            .contains("v3")
    );
    // Truncated.
    assert!(FileDbIndex::parse(&bytes[..bytes.len() / 2]).is_err());
    // Node count mismatch in the footer.
    let mut bad = bytes.clone();
    let count_off = bad.len() - 20;
    bad[count_off..count_off + 4].copy_from_slice(&123u32.to_le_bytes());
    assert!(
        FileDbIndex::parse(&bad)
            .unwrap_err()
            .to_string()
            .contains("node count")
    );
    // A record whose KEY disagrees with FileName.
    let needle = utf16("root.txt");
    let mut bad = bytes.clone();
    let at = bad
        .windows(needle.len())
        .position(|window| window == needle)
        .unwrap();
    bad[at..at + needle.len()].copy_from_slice(&utf16("evil.txt"));
    assert!(
        FileDbIndex::parse(&bad)
            .unwrap_err()
            .to_string()
            .contains("does not match tree path")
    );
}
