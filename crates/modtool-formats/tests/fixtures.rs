//! Fixture-backed validation against the supplied ModTool 5.5 distribution.
//!
//! These tests are skipped (with an explanatory line) when the distribution is
//! not present. The .a7t, .a7tinfo and gamedata.data files stay in their
//! original location and are only read.

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};

use modtool_core::hash::sha256_bytes;
use modtool_formats::filedb::{FileDbDocument, FileDbVersion};
use modtool_formats::filedb_interp::Interpreter;
use modtool_formats::rda::{RdaArchive, RdaVersion};

fn fixture_root() -> Option<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../ModTool_5.5/ModTool");
    root.is_dir().then_some(root)
}

fn files_with_extension(root: &Path, extension: &str) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(dir) = pending.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                pending.push(path);
            } else if path.extension() == Some(OsStr::new(extension)) {
                found.push(path);
            }
        }
    }
    found.sort();
    found
}

fn relative(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

#[test]
fn bundled_a7t_files_are_v22_archives_and_representative_payloads_match() {
    let Some(root) = fixture_root() else {
        eprintln!("skipping fixture test: ModTool 5.5 distribution not present");
        return;
    };
    let archives = files_with_extension(&root, "a7t");
    assert_eq!(
        archives.len(),
        24,
        "expected the 24 bundled map-template archives"
    );

    // Metadata is parsed for all 24.
    for path in &archives {
        let archive = RdaArchive::open(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        assert_eq!(archive.version(), RdaVersion::V2_2);
        let file_size = fs::metadata(path).unwrap().len();
        assert_eq!(archive.file_size(), file_size);
        assert_eq!(archive.blocks().len(), 1, "{}", relative(&root, path));
        assert_eq!(archive.entries().len(), 1, "{}", relative(&root, path));
        let entry = &archive.entries()[0];
        assert_eq!(entry.path, "gamedata.data");
        assert!(entry.flags & 1 != 0, "a7t payload should be compressed");
        assert!(!entry.is_deleted());
    }

    // The 24 archives contain only five distinct FileDB payloads. Extracting
    // each distinct representative also exercises the model's real data.
    let expected: &[(&str, u64, &str, usize)] = &[
        (
            "res/Sessions/Africa/Africa.a7t",
            38_986_837,
            "24514a9738103043f645dd4d064b37587b4cf6db30f6a53f3105d2790629a976",
            271,
        ),
        (
            "res/Sessions/Arctic/Arctic.a7t",
            42_368_164,
            "b1ebb7af1e4cb3476f78e2f597f370906433595293bb712d653f6e77878a5cbb",
            616,
        ),
        (
            "res/Sessions/Moderate/Bermudas.a7t",
            74_161_467,
            "bb7a703468d1b74f3c38425c33eec239001694d09a9266d4f4768aa9649adeef",
            271,
        ),
        (
            "res/Sessions/Moderate/Trelawny Reloaded.a7t",
            74_161_357,
            "18b37eb11f9c7a7ec31f60722fa09b30bd04d471f30ed30a011c352af297b572",
            259,
        ),
        (
            "res/Sessions/Trelawney/trelawney.a7t",
            41_736_149,
            "ee66abb966c2ca4f095d778a9747cbfee9bb2350c7bdbe86c15980d9f2bc9e4a",
            1945,
        ),
    ];
    for &(rel, expected_size, expected_sha, expected_nodes) in expected {
        let archive = RdaArchive::open(root.join(rel)).unwrap();
        let data = archive.read_entry(0).unwrap();
        assert_eq!(data.len() as u64, expected_size, "{rel}");
        assert_eq!(sha256_bytes(&data), expected_sha, "{rel}");

        let document = FileDbDocument::parse(&data)
            .unwrap_or_else(|e| panic!("{rel}: FileDB parse failed: {e}"));
        assert_eq!(document.version(), FileDbVersion::V1, "{rel}");
        assert_eq!(document.node_count, expected_nodes, "{rel}");
        let root_tag = document
            .root_tags()
            .next()
            .expect("GameSessionManager root");
        assert_eq!(root_tag.name, "GameSessionManager", "{rel}");
        assert_eq!(
            document.to_v1_bytes().unwrap(),
            data,
            "{rel}: parsed gamedata must round-trip byte-identically"
        );
    }
}

#[test]
fn bundled_a7tinfo_files_are_filedb_v1_and_element_counts_are_consistent() {
    let Some(root) = fixture_root() else {
        eprintln!("skipping fixture test: ModTool 5.5 distribution not present");
        return;
    };
    let infos = files_with_extension(&root, "a7tinfo");
    assert_eq!(infos.len(), 24);
    for path in &infos {
        let rel = relative(&root, path);
        let data = fs::read(path).unwrap();
        let document = FileDbDocument::parse(&data)
            .unwrap_or_else(|e| panic!("{rel}: FileDB parse failed: {e}"));
        assert_eq!(document.version(), FileDbVersion::V1);
        assert_eq!(
            document.to_v1_bytes().unwrap(),
            data,
            "{rel}: parsed metadata must round-trip byte-identically"
        );
        let root_tag = document
            .root_tags()
            .next()
            .unwrap_or_else(|| panic!("{rel}: no root"));
        assert_eq!(root_tag.name, "MapTemplate", "{rel}");
        let raw_count = root_tag
            .child_attribute("ElementCount")
            .unwrap_or_else(|| panic!("{rel}: ElementCount missing"));
        assert_eq!(raw_count.len(), 4, "{rel}: ElementCount should be i32");
        let declared = i32::from_le_bytes(raw_count.try_into().unwrap());
        assert!(declared >= 0, "{rel}: negative ElementCount");
        let actual = root_tag
            .child_tags()
            .filter(|child| child.name == "TemplateElement")
            .count();
        assert_eq!(
            actual, declared as usize,
            "{rel}: ElementCount vs TemplateElement"
        );

        // Raw hex XML is the interchange format needed for editing. Its IDs
        // are reassigned in encounter order, so compare structure/counts and
        // stable XML rendering rather than the original binary dictionary IDs.
        let xml = document
            .to_hex_xml()
            .unwrap_or_else(|e| panic!("{rel}: to_hex_xml failed: {e}"));
        let from_xml = FileDbDocument::from_hex_xml(&xml)
            .unwrap_or_else(|e| panic!("{rel}: from_hex_xml failed: {e}"));
        let again = from_xml.to_hex_xml().unwrap();
        assert_eq!(again, xml, "{rel}: hex XML round-trip differs");
        assert_eq!(
            (
                from_xml.node_count,
                from_xml.tag_count,
                from_xml.attribute_count
            ),
            (
                document.node_count,
                document.tag_count,
                document.attribute_count
            ),
            "{rel}: node counts changed through hex XML"
        );
        let binary = from_xml.to_v1_bytes().unwrap();
        let reparsed = FileDbDocument::parse(&binary).unwrap();
        assert_eq!(reparsed.to_hex_xml().unwrap(), xml, "{rel}");
    }

    // Spot-check node counts and all three per-kind totals from the reference
    // probe for the Africa metadata file.
    let africa = fs::read(root.join("res/Sessions/Africa/Africa.a7tinfo")).unwrap();
    let doc = FileDbDocument::parse(&africa).unwrap();
    assert_eq!(
        (doc.node_count, doc.tag_count, doc.attribute_count),
        (157, 100, 57)
    );
}

#[test]
fn retail_filedb_v2_and_v3_fixtures_parse_write_and_convert_to_xml() {
    let fixture_dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../_research/validation/filedb_v2_v3_fixtures");
    if !fixture_dir.is_dir() {
        eprintln!("skipping retail FileDB v2/v3 test: fixture directory not present");
        return;
    }
    let mut paths = files_with_extension(&fixture_dir, "a7tinfo");
    paths.sort();
    assert!(
        paths.len() >= 4,
        "expected real v2/v3 fixtures, found {}",
        paths.len()
    );
    let mut seen_versions = Vec::new();
    for path in &paths {
        let rel = path.file_name().unwrap().to_string_lossy().into_owned();
        let data = fs::read(path).unwrap();
        let document = FileDbDocument::parse(&data)
            .unwrap_or_else(|e| panic!("{rel}: FileDB parse failed: {e}"));
        assert!(matches!(
            document.version(),
            FileDbVersion::V2 | FileDbVersion::V3
        ));
        seen_versions.push(document.version());
        let root = document
            .root_tags()
            .next()
            .unwrap_or_else(|| panic!("{rel}: no root"));
        assert_eq!(root.name, "MapTemplate", "{rel}");
        assert_eq!(
            document.to_bytes().unwrap(),
            data,
            "{rel}: v2/v3 writer must round-trip byte-identically"
        );

        let xml = document
            .to_hex_xml()
            .unwrap_or_else(|e| panic!("{rel}: to_hex_xml: {e}"));
        let from_xml = FileDbDocument::from_hex_xml(&xml)
            .unwrap_or_else(|e| panic!("{rel}: from_hex_xml: {e}"));
        assert_eq!(
            (
                from_xml.node_count,
                from_xml.tag_count,
                from_xml.attribute_count
            ),
            (
                document.node_count,
                document.tag_count,
                document.attribute_count
            ),
            "{rel}: node counts changed through hex XML"
        );
        let binary_v1 = from_xml.to_v1_bytes().unwrap();
        let reparsed = FileDbDocument::parse(&binary_v1).unwrap();
        assert_eq!(reparsed.to_hex_xml().unwrap(), xml, "{rel}");
    }
    assert!(seen_versions.contains(&FileDbVersion::V2));
    assert!(seen_versions.contains(&FileDbVersion::V3));
}

#[test]
fn typed_filedb_interpreter_matches_reference_metadata_values() {
    let Some(root) = fixture_root() else {
        eprintln!("skipping fixture test: ModTool 5.5 distribution not present");
        return;
    };
    let rules_dir = root.join("bin/FileFormats");
    let mut parsed_rule_files = 0;
    for entry in fs::read_dir(&rules_dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().and_then(|x| x.to_str()) != Some("xml") {
            continue;
        }
        let xml = fs::read_to_string(&path).unwrap();
        Interpreter::parse(&xml)
            .unwrap_or_else(|e| panic!("{}: interpreter parse failed: {e}", path.display()));
        parsed_rule_files += 1;
    }
    assert_eq!(parsed_rule_files, 13);

    let rules = fs::read_to_string(rules_dir.join("a7tinfo.xml")).unwrap();
    let interpreter = Interpreter::parse(&rules).unwrap();
    let africa =
        FileDbDocument::parse(&fs::read(root.join("res/Sessions/Africa/Africa.a7tinfo")).unwrap())
            .unwrap();
    let xml = interpreter.interpret(&africa).unwrap();
    for expected in [
        "<Size>1856 1856</Size>",
        "<PlayableArea>200 200 1656 1656</PlayableArea>",
        "<ElementCount>17</ElementCount>",
        "<id>Starter</id>",
        "<Size>Large</Size>",
    ] {
        assert!(xml.contains(expected), "missing {expected:?}\n{xml}");
    }
    let exported = interpreter
        .export(&xml)
        .expect("interpreted metadata must export through the same rules");
    assert_eq!(
        interpreter.interpret(&exported).unwrap(),
        xml,
        "interpreted XML → raw FileDB → interpreted XML must be stable"
    );

    let arctic =
        FileDbDocument::parse(&fs::read(root.join("res/Sessions/Arctic/Arctic.a7tinfo")).unwrap())
            .unwrap();
    let arctic_xml = interpreter.interpret(&arctic).unwrap();
    assert!(
        arctic_xml.contains("<Size>1920 1920</Size>"),
        "{arctic_xml}"
    );
    assert!(
        arctic_xml.contains("<ElementCount>47</ElementCount>"),
        "{arctic_xml}"
    );
    let arctic_exported = interpreter.export(&arctic_xml).unwrap();
    assert_eq!(interpreter.interpret(&arctic_exported).unwrap(), arctic_xml);

    // The stock Island_Gamedata interpreter is not meant for .a7tinfo metadata,
    // but FileDBReader converts each node inside a try/catch and leaves failed
    // nodes as raw hex. The recovered per-node tolerance therefore changes this
    // from an error to a successful interpretation with fallbacks: all 21
    // wrong-sized Default Int32 nodes (13 "Size" and 8 "id" leaves) stay hex,
    // everything else converts, and export preserves the fallbacks.
    let gamedata_rules = fs::read_to_string(rules_dir.join("Island_Gamedata.xml")).unwrap();
    let gamedata_interpreter = Interpreter::parse(&gamedata_rules).unwrap();
    let gamedata_interpreted = gamedata_interpreter
        .interpret_with_report(&africa)
        .expect("stock Island_Gamedata must tolerate metadata nodes it cannot convert");
    assert_eq!(gamedata_interpreted.report.len(), 21);
    assert_eq!(gamedata_interpreted.report.default_count(), 21);
    let mut fallback_names: BTreeMap<&str, usize> = BTreeMap::new();
    for fallback in gamedata_interpreted.report.fallbacks() {
        assert_eq!(
            fallback.rule,
            modtool_formats::filedb_interp::FallbackRule::Default
        );
        assert_eq!(fallback.target_type, "Int32");
        *fallback_names
            .entry(fallback.node_name.as_str())
            .or_insert(0) += 1;
    }
    assert_eq!(fallback_names, BTreeMap::from([("Size", 13), ("id", 8)]));
    assert!(
        gamedata_interpreted
            .xml
            .contains("<Size modtool-unconverted=\"true\">4007000040070000</Size>")
    );
    assert!(
        gamedata_interpreted
            .xml
            .contains("<id modtool-unconverted=\"true\">0100</id>")
    );
    let gamedata_exported = gamedata_interpreter
        .export_with_report(&gamedata_interpreted.xml)
        .unwrap();
    assert!(gamedata_exported.report.is_empty());
    assert_eq!(gamedata_exported.report.preserved_count(), 21);
    assert_eq!(gamedata_exported.document.node_count, africa.node_count);
    assert_eq!(
        gamedata_interpreter
            .interpret(&gamedata_exported.document)
            .unwrap(),
        gamedata_interpreted.xml
    );
}
