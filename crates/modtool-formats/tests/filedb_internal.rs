//! InternalCompression tests for the typed FileDB interpreter.
//!
//! Covers the recovered FileDBReader behavior:
//! - `/Converts/InternalCompression/Element` parsing and defaults,
//! - nested FileDB expansion during `interpret` (with `ReplaceTagNames`),
//! - folding nested XML back to raw FileDB bytes during `export`,
//! - `CompressionVersion` selecting the nested FileDB version,
//! - refreshing a preceding `ByteCount` sibling with the serialized length.
//!
//! Synthetic cases are backed by the bundled interpreter rules and by the real
//! `AreaManagerData/None/Data` nested FileDB from the bundled Africa map.

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use modtool_formats::filedb::{FileDbDocument, FileDbTag, FileDbVersion};
use modtool_formats::filedb_interp::Interpreter;
use modtool_formats::rda::RdaArchive;

fn fixture_root() -> Option<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../ModTool_5.5/ModTool");
    root.is_dir().then_some(root)
}

fn hex_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        write!(out, "{byte:02X}").expect("writing to a String cannot fail");
    }
    out
}

fn write_7bit(out: &mut Vec<u8>, mut value: u32) {
    while value >= 0x80 {
        out.push((value as u8 & 0x7f) | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
}

/// Hand-encode a FileDB v1 document. `nodes` holds the node records without
/// the final root terminator; this is used to build a nested FileDB whose
/// dictionary contains a raw tag name that is not a valid XML element name.
fn encode_v1(tags: &[(&str, u16)], attributes: &[(&str, u16)], nodes: &[u8]) -> Vec<u8> {
    let mut out = nodes.to_vec();
    out.extend_from_slice(&0u16.to_le_bytes());
    let dictionary_offset = u32::try_from(out.len()).unwrap();
    for entries in [tags, attributes] {
        write_7bit(&mut out, entries.len() as u32);
        for &(name, id) in entries {
            out.extend_from_slice(name.as_bytes());
            out.push(0);
            out.extend_from_slice(&id.to_le_bytes());
        }
    }
    out.extend_from_slice(&dictionary_offset.to_le_bytes());
    out
}

/// Outer document whose `AreaManagerData` mirrors the real gamedata layout:
/// `<None>0200</None>` followed by `<None><ByteCount/><Data/></None>`.
fn outer_area_manager_xml(nested_hex: &str, byte_count_hex: &str) -> String {
    format!(
        "<Content>\n  <GameSessionManager>\n    <AreaManagerData>\n      <None>0200</None>\n      <None>\n        <ByteCount>{byte_count_hex}</ByteCount>\n        <Data>{nested_hex}</Data>\n      </None>\n    </AreaManagerData>\n  </GameSessionManager>\n</Content>\n"
    )
}

/// The `None` tag child of `GameSessionManager/AreaManagerData` that holds
/// `ByteCount` and `Data` (the first `None` is a plain attribute).
fn area_manager_data_none(document: &FileDbDocument) -> &FileDbTag {
    let root = document.root_tags().next().expect("root tag");
    assert_eq!(root.name, "GameSessionManager");
    let area = root
        .child_tag("AreaManagerData")
        .expect("AreaManagerData tag");
    area.child_tags()
        .find(|tag| tag.name == "None" && tag.child_attribute("ByteCount").is_some())
        .expect("None tag with ByteCount/Data")
}

fn byte_count_of(document: &FileDbDocument) -> i32 {
    let raw = area_manager_data_none(document)
        .child_attribute("ByteCount")
        .expect("ByteCount attribute");
    assert_eq!(raw.len(), 4, "ByteCount must be an Int32");
    i32::from_le_bytes(raw.try_into().unwrap())
}

fn nested_data_of(document: &FileDbDocument) -> Vec<u8> {
    area_manager_data_none(document)
        .child_attribute("Data")
        .expect("Data attribute")
        .to_vec()
}

/// Read the real `gamedata.data` payload from a bundled `.a7t` archive and
/// return the raw nested `AreaManagerData/None/Data` blob plus its `ByteCount`.
fn bundled_nested_blob(root: &Path, archive_rel: &str) -> (Vec<u8>, Vec<u8>) {
    let archive = RdaArchive::open(root.join(archive_rel)).unwrap();
    let payload = archive.read_entry(0).unwrap();
    let document = FileDbDocument::parse(&payload).unwrap();
    let area = document
        .root_tags()
        .next()
        .unwrap()
        .child_tag("AreaManagerData")
        .unwrap();
    let none = area
        .child_tags()
        .find(|tag| tag.name == "None" && tag.child_attribute("Data").is_some())
        .unwrap();
    (
        none.child_attribute("Data").unwrap().to_vec(),
        none.child_attribute("ByteCount").unwrap().to_vec(),
    )
}

#[test]
fn interpret_expands_nested_filedb_and_export_round_trips() {
    // Raw nested FileDB containing a tag and an attribute both named
    // "Delayed Construction" (the invalid XML name the real rule repairs),
    // a zero-length attribute, and ordinary values.
    let mut nodes = Vec::new();
    nodes.extend_from_slice(&2u16.to_le_bytes()); // <AreaObjectManager>
    nodes.extend_from_slice(&3u16.to_le_bytes()); // <Delayed Construction>
    nodes.extend_from_slice(&0x8001u16.to_le_bytes()); // Value = 7
    nodes.push(4);
    nodes.extend_from_slice(&7i32.to_le_bytes());
    nodes.extend_from_slice(&4u16.to_le_bytes()); // <Child />
    nodes.extend_from_slice(&0u16.to_le_bytes());
    nodes.extend_from_slice(&0u16.to_le_bytes()); // close Delayed Construction
    nodes.extend_from_slice(&0x8002u16.to_le_bytes()); // attr Delayed Construction = 5
    nodes.push(4);
    nodes.extend_from_slice(&5i32.to_le_bytes());
    nodes.extend_from_slice(&0x8003u16.to_le_bytes()); // Note = "hi"
    nodes.push(2);
    nodes.extend_from_slice(b"hi");
    nodes.extend_from_slice(&0x8004u16.to_le_bytes()); // Empty attribute (0 bytes)
    nodes.push(0);
    nodes.extend_from_slice(&5u16.to_le_bytes()); // <PlainTag>
    nodes.extend_from_slice(&0x8005u16.to_le_bytes()); // Count = 42
    nodes.push(4);
    nodes.extend_from_slice(&42i32.to_le_bytes());
    nodes.extend_from_slice(&0u16.to_le_bytes()); // close PlainTag
    nodes.extend_from_slice(&0u16.to_le_bytes()); // close AreaObjectManager
    let nested = encode_v1(
        &[
            ("AreaObjectManager", 2),
            ("Delayed Construction", 3),
            ("Child", 4),
            ("PlainTag", 5),
        ],
        &[
            ("Value", 0x8001),
            ("Delayed Construction", 0x8002),
            ("Note", 0x8003),
            ("Empty", 0x8004),
            ("Count", 0x8005),
        ],
        &nodes,
    );
    // Sanity-check the hand-built nested document through the public parser.
    let nested_document = FileDbDocument::parse(&nested).unwrap();
    assert_eq!(
        (
            nested_document.node_count,
            nested_document.tag_count,
            nested_document.attribute_count
        ),
        (9, 4, 5)
    );

    let outer_xml = outer_area_manager_xml(&hex_encode(&nested), "00000000");
    let outer = FileDbDocument::from_hex_xml(&outer_xml).unwrap();

    let rules_xml = r#"
<Converts>
  <Default Type="Int32" />
  <InternalCompression>
    <Element Path="//AreaManagerData/None/Data" CompressionVersion="1">
      <ReplaceTagNames>
        <Entry Original="Delayed Construction" Replacement="DelayedConstruction"/>
      </ReplaceTagNames>
    </Element>
  </InternalCompression>
  <Converts>
    <Convert Path="//AreaManagerData/None[not(ByteCount)]" Type="Int16"/>
    <Convert Path="//Note" Type="String" Encoding="UTF-8"/>
  </Converts>
</Converts>
"#;
    let interpreter = Interpreter::parse(rules_xml).unwrap();
    let rules = interpreter.internal_compression_rules();
    assert_eq!(rules.len(), 1);
    assert_eq!(rules[0].path(), "//AreaManagerData/None/Data");
    assert_eq!(rules[0].compression_version(), 1);
    assert_eq!(
        rules[0].replace_tag_names(),
        [(
            "Delayed Construction".to_owned(),
            "DelayedConstruction".to_owned()
        )]
    );

    let interpreted = interpreter.interpret(&outer).unwrap();
    for expected in [
        "<AreaObjectManager>",
        "<DelayedConstruction>",
        "<Value>7</Value>",
        "<Child />",
        "<DelayedConstruction>5</DelayedConstruction>",
        "<Note>hi</Note>",
        "<Empty modtool-empty-attribute=\"true\" />",
        "<Count>42</Count>",
        "<ByteCount>0</ByteCount>",
        "<None>2</None>",
    ] {
        assert!(
            interpreted.contains(expected),
            "missing {expected:?} in:\n{interpreted}"
        );
    }
    assert!(
        !interpreted.contains("Delayed Construction"),
        "raw invalid tag name leaked into interpreted XML:\n{interpreted}"
    );
    // The internal path node must have been expanded rather than left as hex.
    assert!(!interpreted.contains("00000000</Data>"));
    let data_start = interpreted.find("<Data>").expect("<Data> element");
    let data_end = interpreted.find("</Data>").expect("</Data> element");
    assert!(interpreted[data_start..data_end].contains("<Content>"));

    let exported = interpreter.export(&interpreted).unwrap();
    let data = nested_data_of(&exported);
    assert_eq!(byte_count_of(&exported), data.len() as i32);
    let reparsed = FileDbDocument::parse(&data).expect("exported nested FileDB parses");
    assert_eq!(reparsed.version(), FileDbVersion::V1);
    assert_eq!(
        (
            reparsed.node_count,
            reparsed.tag_count,
            reparsed.attribute_count
        ),
        (9, 4, 5),
        "zero-length attributes and nested node counts must survive export"
    );
    let root = reparsed.root_tags().next().unwrap();
    assert_eq!(root.name, "AreaObjectManager");
    let delayed_tag = root
        .child_tags()
        .find(|tag| tag.name == "Delayed Construction")
        .expect("invalid tag name restored on export");
    assert_eq!(
        delayed_tag.child_attribute("Value").unwrap(),
        7i32.to_le_bytes()
    );
    assert!(delayed_tag.child_tag("Child").is_some());
    assert_eq!(
        root.child_attribute("Delayed Construction").unwrap(),
        5i32.to_le_bytes(),
        "invalid attribute name restored on export"
    );
    assert_eq!(root.child_attribute("Note").unwrap(), b"hi");
    assert_eq!(root.child_attribute("Empty").unwrap(), b"");
    let plain = root.child_tag("PlainTag").unwrap();
    assert_eq!(plain.child_attribute("Count").unwrap(), 42i32.to_le_bytes());

    // The only difference on a second interpret is the refreshed ByteCount.
    let re_interpreted = interpreter.interpret(&exported).unwrap();
    let expected = interpreted.replace(
        "<ByteCount>0</ByteCount>",
        &format!("<ByteCount>{}</ByteCount>", data.len()),
    );
    assert_eq!(re_interpreted, expected);
    assert_eq!(
        interpreter
            .export(&re_interpreted)
            .unwrap()
            .to_hex_xml()
            .unwrap(),
        exported.to_hex_xml().unwrap(),
        "export must be stable once ByteCount is correct"
    );
}

#[test]
fn multiple_matching_nodes_expand_and_export_with_optional_byte_count() {
    let nested_one =
        FileDbDocument::from_hex_xml("<Content><First><Value>01000000</Value></First></Content>")
            .unwrap()
            .to_bytes()
            .unwrap();
    let nested_two =
        FileDbDocument::from_hex_xml("<Content><Second><Value>02000000</Value></Second></Content>")
            .unwrap()
            .to_bytes()
            .unwrap();
    let nested_empty = FileDbDocument::from_hex_xml("<Content />")
        .unwrap()
        .to_bytes()
        .unwrap();
    let outer_xml = format!(
        "<Content><GameSessionManager><AreaManagerData><None><ByteCount>{}</ByteCount><Data>{}</Data></None><None><Data>{}</Data></None><None><Data>{}</Data></None></AreaManagerData></GameSessionManager></Content>",
        hex_encode(&(nested_one.len() as i32).to_le_bytes()),
        hex_encode(&nested_one),
        hex_encode(&nested_two),
        hex_encode(&nested_empty),
    );
    let outer = FileDbDocument::from_hex_xml(&outer_xml).unwrap();
    let interpreter = Interpreter::parse(
        r#"
<Converts>
  <InternalCompression>
    <Element Path="//AreaManagerData/None/Data" CompressionVersion="1">
      <ReplaceTagNames>
        <Entry Original="First" Replacement="FirstRenamed"/>
      </ReplaceTagNames>
    </Element>
  </InternalCompression>
  <Converts>
    <Convert Path="//Value" Type="Int32"/>
    <Convert Path="//AreaManagerData/None/ByteCount" Type="Int32"/>
  </Converts>
</Converts>
"#,
    )
    .unwrap();

    let interpreted = interpreter.interpret(&outer).unwrap();
    let expected_byte_count = format!("<ByteCount>{}</ByteCount>", nested_one.len());
    for expected in [
        "<FirstRenamed>",
        "<Value>1</Value>",
        "<Second>",
        "<Value>2</Value>",
        "<Content />",
        expected_byte_count.as_str(),
    ] {
        assert!(
            interpreted.contains(expected),
            "missing {expected:?} in:\n{interpreted}"
        );
    }
    assert_eq!(interpreted.matches("<Data>").count(), 3);
    assert_eq!(
        interpreted.matches("<Content").count(),
        4,
        "outer <Content> plus three nested Content elements"
    );
    assert!(!interpreted.contains("<First>"));

    let exported = interpreter.export(&interpreted).unwrap();
    let root = exported.root_tags().next().unwrap();
    let none_tags: Vec<&FileDbTag> = root
        .child_tag("AreaManagerData")
        .unwrap()
        .child_tags()
        .filter(|tag| tag.name == "None")
        .collect();
    assert_eq!(none_tags.len(), 3);
    // First node: ByteCount refreshed and nested bytes match the raw converter.
    assert_eq!(
        none_tags[0].child_attribute("ByteCount").unwrap(),
        (nested_one.len() as i32).to_le_bytes()
    );
    assert_eq!(
        none_tags[0].child_attribute("Data").unwrap(),
        nested_one.as_slice()
    );
    // Second node: no ByteCount sibling, but Data is still folded back.
    assert!(none_tags[1].child_attribute("ByteCount").is_none());
    assert_eq!(
        none_tags[1].child_attribute("Data").unwrap(),
        nested_two.as_slice()
    );
    // Third node: an empty nested FileDB round-trips too.
    assert!(none_tags[2].child_attribute("ByteCount").is_none());
    assert_eq!(
        none_tags[2].child_attribute("Data").unwrap(),
        nested_empty.as_slice()
    );
    assert_eq!(
        interpreter.interpret(&exported).unwrap(),
        interpreted,
        "multiple matches and the optional ByteCount must be stable"
    );
}

#[test]
fn compression_version_selects_nested_output_version_and_read_auto_detects() {
    // The nested export must assign IDs and dictionary entries exactly like
    // the crate's raw `from_hex_xml` converter, so the serialized bytes can be
    // compared exactly across versions, including a nested tag.
    let base = FileDbDocument::from_hex_xml(
        "<Content>\n  <Root>\n    <Count>01000000</Count>\n    <Label>68656C6C6F</Label>\n    <Flag modtool-empty-attribute=\"true\" />\n    <Empty />\n  </Root>\n</Content>\n",
    )
    .unwrap();
    assert_eq!(
        (base.node_count, base.tag_count, base.attribute_count),
        (5, 2, 3)
    );

    // (version of the embedded nested blob, version requested for export).
    // The mixed pairs prove that reading auto-detects the nested version and
    // that CompressionVersion only drives serialization.
    let cases = [
        (FileDbVersion::V1, 1),
        (FileDbVersion::V2, 2),
        (FileDbVersion::V3, 3),
        (FileDbVersion::V2, 3),
        (FileDbVersion::V3, 1),
    ];
    for (input_version, output_version) in cases {
        let input_bytes = base.clone().with_version(input_version).to_bytes().unwrap();
        let expected_bytes = base
            .clone()
            .with_version(FileDbVersion::from_number(output_version).unwrap())
            .to_bytes()
            .unwrap();
        let expected_length = i32::try_from(expected_bytes.len()).unwrap();
        let outer = FileDbDocument::from_hex_xml(&outer_area_manager_xml(
            &hex_encode(&input_bytes),
            &hex_encode(&expected_length.to_le_bytes()),
        ))
        .unwrap();
        let rules_xml = format!(
            r#"
<Converts>
  <InternalCompression>
    <Element Path="//AreaManagerData/None/Data" CompressionVersion="{output_version}" />
  </InternalCompression>
  <Converts>
    <Convert Path="//Count" Type="Int32"/>
    <Convert Path="//Label" Type="String" Encoding="UTF-8"/>
  </Converts>
</Converts>
"#
        );
        let interpreter = Interpreter::parse(&rules_xml).unwrap();
        assert_eq!(
            interpreter.internal_compression_rules()[0].compression_version(),
            i32::from(output_version)
        );
        let interpreted = interpreter.interpret(&outer).unwrap();
        for expected in [
            "<Root>",
            "<Count>1</Count>",
            "<Label>hello</Label>",
            "<Flag modtool-empty-attribute=\"true\" />",
            "<Empty />",
        ] {
            assert!(
                interpreted.contains(expected),
                "case {input_version:?}->{output_version}: missing {expected:?}\n{interpreted}"
            );
        }
        let exported = interpreter.export(&interpreted).unwrap();
        let output_bytes = nested_data_of(&exported);
        assert_eq!(
            output_bytes, expected_bytes,
            "case {input_version:?}->{output_version}: nested bytes mismatch"
        );
        assert_eq!(byte_count_of(&exported), expected_length);
        assert_eq!(
            FileDbDocument::parse(&output_bytes).unwrap().version(),
            FileDbVersion::from_number(output_version).unwrap()
        );
        if output_version == 2 {
            assert!(output_bytes.ends_with(&[8, 0, 0, 0, 0xfe, 0xff, 0xff, 0xff]));
        }
        if output_version == 3 {
            assert!(output_bytes.ends_with(&[8, 0, 0, 0, 0xfd, 0xff, 0xff, 0xff]));
        }
        // ByteCount was initialized to the correct length, so interpreting the
        // exported document reproduces the first interpretation exactly.
        assert_eq!(interpreter.interpret(&exported).unwrap(), interpreted);
    }

    // CompressionVersion is optional and defaults to 1 (the bundled rules also
    // omit it in some files, e.g. internalfiledbtest.xml).
    let default_rules = Interpreter::parse(
        r#"<Converts><InternalCompression><Element Path="//AreaManagerData/None/Data"/></InternalCompression></Converts>"#,
    )
    .unwrap();
    assert_eq!(
        default_rules.internal_compression_rules()[0].compression_version(),
        1
    );

    // Unsupported versions are accepted at parse time (like the recovered
    // int.Parse) and rejected when a nested blob is written.
    let outer = FileDbDocument::from_hex_xml(&outer_area_manager_xml(
        &hex_encode(
            &base
                .clone()
                .with_version(FileDbVersion::V1)
                .to_bytes()
                .unwrap(),
        ),
        "00000000",
    ))
    .unwrap();
    let v1_interpreted = default_rules.interpret(&outer).unwrap();
    for bad in ["0", "4", "-1", "65536"] {
        let rules = format!(
            r#"<Converts><InternalCompression><Element Path="//AreaManagerData/None/Data" CompressionVersion="{bad}"/></InternalCompression></Converts>"#
        );
        let interpreter = Interpreter::parse(&rules).unwrap();
        assert_eq!(
            interpreter.internal_compression_rules()[0].compression_version(),
            bad.parse::<i32>().unwrap()
        );
        let error = interpreter.export(&v1_interpreted).unwrap_err();
        assert!(
            matches!(
                error,
                modtool_formats::filedb_interp::InterpreterError::Unsupported(_)
            ),
            "CompressionVersion={bad} should be unsupported, got {error:?}"
        );
    }
}

#[test]
fn export_requires_direct_content_child_and_valid_nested_values() {
    let rules = Interpreter::parse(
        r#"<Converts><InternalCompression><Element Path="//AreaManagerData/None/Data" CompressionVersion="1"/></InternalCompression></Converts>"#,
    )
    .unwrap();

    // No ./Content child at all.
    let no_content = "<Content><GameSessionManager><AreaManagerData><None><Data>0102</Data></None></AreaManagerData></GameSessionManager></Content>";
    let error = rules.export(no_content).unwrap_err();
    assert!(
        error.to_string().contains("Content"),
        "unexpected error: {error}"
    );

    // Content exists but not as a direct child.
    let nested_content = "<Content><GameSessionManager><AreaManagerData><None><Data><Wrapper><Content /></Wrapper></Data></None></AreaManagerData></GameSessionManager></Content>";
    let error = rules.export(nested_content).unwrap_err();
    assert!(
        error.to_string().contains("Content"),
        "unexpected error: {error}"
    );

    // A non-hex leaf inside the nested Content is reported, not silently kept.
    let bad_hex = "<Content><GameSessionManager><AreaManagerData><None><Data><Content><Root><Count>not-hex</Count></Root></Content></Data></None></AreaManagerData></GameSessionManager></Content>";
    let error = rules.export(bad_hex).unwrap_err();
    assert!(
        error.to_string().contains("hex"),
        "unexpected error: {error}"
    );

    // A valid empty Content serializes an empty FileDB document.
    let empty_content = "<Content><GameSessionManager><AreaManagerData><None><ByteCount>00000000</ByteCount><Data><Content /></Data></None></AreaManagerData></GameSessionManager></Content>";
    let exported = rules.export(empty_content).unwrap();
    let data = nested_data_of(&exported);
    assert_eq!(byte_count_of(&exported), data.len() as i32);
    let nested = FileDbDocument::parse(&data).unwrap();
    assert_eq!(nested.root_tags().count(), 0);
}

#[test]
fn interpret_errors_on_malformed_or_missing_nested_payloads() {
    let rules = Interpreter::parse(
        r#"<Converts><InternalCompression><Element Path="//AreaManagerData/None/Data"/></InternalCompression></Converts>"#,
    )
    .unwrap();

    // Raw FileDB attributes are bytes, so their hex text is always valid hex
    // by construction; malformed payload failures are truncated or invalid
    // FileDB data rather than non-hex text.
    let cases = [
        (
            "not a FileDB",
            "<Content><AreaManagerData><None><Data>00</Data></None></AreaManagerData></Content>",
        ),
        (
            "bad v1 dictionary offset",
            "<Content><AreaManagerData><None><Data>DEADBEEF</Data></None></AreaManagerData></Content>",
        ),
        (
            "empty attribute",
            "<Content><AreaManagerData><None><Data modtool-empty-attribute=\"true\" /></None></AreaManagerData></Content>",
        ),
        (
            "empty tag without text",
            "<Content><AreaManagerData><None><Data /></None></AreaManagerData></Content>",
        ),
    ];
    for (label, xml) in cases {
        let document = FileDbDocument::from_hex_xml(xml).unwrap();
        let error = rules.interpret(&document).unwrap_err();
        assert!(
            error.to_string().contains("InternalCompression")
                || error.to_string().contains("nested FileDB"),
            "{label}: unexpected error: {error}"
        );
    }

    // A rule whose Path selects nothing is a no-op, not an error.
    let unmatched = FileDbDocument::from_hex_xml(
        "<Content><GameSessionManager><Other>01000000</Other></GameSessionManager></Content>",
    )
    .unwrap();
    let interpreted = rules.interpret(&unmatched).unwrap();
    assert!(interpreted.contains("<Other>01000000</Other>"));
}

#[test]
fn parse_validates_internal_compression_rules_and_keeps_document_order() {
    // Two groups, three elements: order must be preserved, optional
    // ReplaceTagNames is allowed, and CompressionVersion defaults to 1.
    let interpreter = Interpreter::parse(
        r#"
<Converts>
  <InternalCompression>
    <Element Path="//A" CompressionVersion="2">
      <ReplaceTagNames>
        <Entry Original="Bad Name" Replacement="GoodName"/>
        <Entry Original="Other Name" Replacement="OtherName"/>
      </ReplaceTagNames>
    </Element>
    <Element Path="//B" />
  </InternalCompression>
  <InternalCompression>
    <Element Path="//C" CompressionVersion=" 3 "/>
  </InternalCompression>
</Converts>
"#,
    )
    .unwrap();
    let rules = interpreter.internal_compression_rules();
    assert_eq!(rules.len(), 3);
    assert_eq!(rules[0].path(), "//A");
    assert_eq!(rules[0].compression_version(), 2);
    assert_eq!(rules[0].replace_tag_names().len(), 2);
    assert_eq!(rules[1].path(), "//B");
    assert_eq!(rules[1].compression_version(), 1);
    assert!(rules[1].replace_tag_names().is_empty());
    assert_eq!(rules[2].path(), "//C");
    assert_eq!(rules[2].compression_version(), 3);

    // An empty <InternalCompression /> group is valid and contributes nothing.
    let empty = Interpreter::parse("<Converts><InternalCompression /></Converts>").unwrap();
    assert!(empty.internal_compression_rules().is_empty());

    let invalid = [
        (
            "missing Path",
            r#"<Converts><InternalCompression><Element CompressionVersion="1"/></InternalCompression></Converts>"#,
        ),
        (
            "non-numeric CompressionVersion",
            r#"<Converts><InternalCompression><Element Path="//A" CompressionVersion="v1"/></InternalCompression></Converts>"#,
        ),
        (
            "Entry without Replacement",
            r#"<Converts><InternalCompression><Element Path="//A"><ReplaceTagNames><Entry Original="X"/></ReplaceTagNames></Element></InternalCompression></Converts>"#,
        ),
        (
            "Entry without Original",
            r#"<Converts><InternalCompression><Element Path="//A"><ReplaceTagNames><Entry Replacement="Y"/></ReplaceTagNames></Element></InternalCompression></Converts>"#,
        ),
        (
            "duplicate Original",
            r#"<Converts><InternalCompression><Element Path="//A"><ReplaceTagNames><Entry Original="X" Replacement="Y"/><Entry Original="X" Replacement="Z"/></ReplaceTagNames></Element></InternalCompression></Converts>"#,
        ),
        (
            "duplicate Replacement",
            r#"<Converts><InternalCompression><Element Path="//A"><ReplaceTagNames><Entry Original="X" Replacement="Y"/><Entry Original="Z" Replacement="Y"/></ReplaceTagNames></Element></InternalCompression></Converts>"#,
        ),
        (
            "invalid internal path rejected on use",
            r#"<Converts><InternalCompression><Element Path="A/B" CompressionVersion="1"/></InternalCompression></Converts>"#,
        ),
    ];
    for (label, xml) in invalid {
        match label {
            "invalid internal path rejected on use" => {
                // Paths are only validated when used, matching the Convert rules.
                let interpreter = Interpreter::parse(xml).unwrap();
                let document =
                    FileDbDocument::from_hex_xml("<Content><A><B>01000000</B></A></Content>")
                        .unwrap();
                let error = interpreter.interpret(&document).unwrap_err();
                assert!(
                    matches!(
                        error,
                        modtool_formats::filedb_interp::InterpreterError::BadXPath { .. }
                    ),
                    "{label}: unexpected error: {error:?}"
                );
            }
            _ => {
                let error = Interpreter::parse(xml).unwrap_err();
                assert!(
                    matches!(
                        error,
                        modtool_formats::filedb_interp::InterpreterError::Xml(_)
                    ),
                    "{label}: unexpected error: {error:?}"
                );
            }
        }
    }
}

#[test]
fn bundled_interpreters_declare_expected_internal_compression_rules() {
    let Some(root) = fixture_root() else {
        eprintln!("skipping bundled-internal-rule test: ModTool 5.5 distribution not present");
        return;
    };
    let rules_dir = root.join("bin/FileFormats");
    // (file, rule count, internal path, CompressionVersion, expected replacement)
    type ExpectedRule<'a> = (
        &'a str,
        usize,
        Option<&'a str>,
        i32,
        Option<(&'a str, &'a str)>,
    );
    let expected: &[ExpectedRule<'_>] = &[
        (
            "Island_Gamedata.xml",
            1,
            Some("//AreaManagerData/None/Data"),
            1,
            Some(("Delayed Construction", "DelayedConstruction")),
        ),
        (
            "Island_Gamedata_V2.xml",
            1,
            Some("//AreaManagerData/None/Data"),
            1,
            Some(("Delayed Construction", "DelayedConstruction")),
        ),
        (
            "Island_RD3D.xml",
            1,
            Some("//AreaManagerData/None/Data"),
            1,
            None,
        ),
        (
            "map_Gamedata.xml",
            1,
            Some("//AreaManagerData/None/Data"),
            1,
            None,
        ),
        (
            "listtest.xml",
            1,
            Some("//AreaManagerData/None/Data"),
            1,
            None,
        ),
        (
            "internalfiledbtest.xml",
            1,
            Some("//AreaManagerData/None/Data"),
            1,
            None,
        ),
        ("a7tinfo.xml", 0, None, 0, None),
        ("ctt.xml", 0, None, 0, None),
        ("FcFile.xml", 0, None, 0, None),
        ("FcFile_2070.xml", 0, None, 0, None),
        ("infotip.xml", 0, None, 0, None),
        ("rdp.xml", 0, None, 0, None),
        ("tmc.xml", 0, None, 0, None),
    ];
    let mut parsed = 0;
    for &(file, count, path, version, replacement) in expected {
        let xml = fs::read_to_string(rules_dir.join(file))
            .unwrap_or_else(|error| panic!("{file}: {error}"));
        let interpreter =
            Interpreter::parse(&xml).unwrap_or_else(|error| panic!("{file}: {error}"));
        let rules = interpreter.internal_compression_rules();
        assert_eq!(rules.len(), count, "{file}: InternalCompression rule count");
        if let Some(path) = path {
            assert_eq!(rules[0].path(), path, "{file}");
            assert_eq!(rules[0].compression_version(), version, "{file}");
            match replacement {
                Some((original, replacement)) => assert_eq!(
                    rules[0].replace_tag_names(),
                    [(original.to_owned(), replacement.to_owned())],
                    "{file}"
                ),
                None => assert!(rules[0].replace_tag_names().is_empty(), "{file}"),
            }
        }
        parsed += 1;
    }
    assert_eq!(parsed, 13);
}

#[test]
fn bundled_africa_nested_blob_round_trips_through_bundled_island_gamedata_rules() {
    let Some(root) = fixture_root() else {
        eprintln!("skipping real-nested-blob test: ModTool 5.5 distribution not present");
        return;
    };
    let archive_path = root.join("res/Sessions/Africa/Africa.a7t");
    if !archive_path.is_file() {
        eprintln!("skipping real-nested-blob test: Africa.a7t not present");
        return;
    }
    let archive = RdaArchive::open(&archive_path).unwrap();
    let payload = archive.read_entry(0).unwrap();
    let document = FileDbDocument::parse(&payload).unwrap();
    let area = document
        .root_tags()
        .next()
        .unwrap()
        .child_tag("AreaManagerData")
        .unwrap();
    let none = area
        .child_tags()
        .find(|tag| tag.name == "None" && tag.child_attribute("Data").is_some())
        .unwrap();
    let real_nested = none.child_attribute("Data").unwrap().to_vec();
    let real_byte_count = none.child_attribute("ByteCount").unwrap().to_vec();
    assert_eq!(real_nested.len(), 351, "Africa nested blob size");
    assert_eq!(
        i32::from_le_bytes(real_byte_count.clone().try_into().unwrap()),
        real_nested.len() as i32
    );
    let real_nested_doc = FileDbDocument::parse(&real_nested).unwrap();
    assert_eq!(
        (
            real_nested_doc.node_count,
            real_nested_doc.tag_count,
            real_nested_doc.attribute_count
        ),
        (19, 15, 4)
    );
    drop(document);
    drop(payload);

    // Embed the real nested blob inside a small outer document with the same
    // path, then run the real bundled Island_Gamedata interpreter over it.
    let outer = FileDbDocument::from_hex_xml(&outer_area_manager_xml(
        &hex_encode(&real_nested),
        &hex_encode(&real_byte_count),
    ))
    .unwrap();
    let rules = fs::read_to_string(root.join("bin/FileFormats/Island_Gamedata.xml")).unwrap();
    let interpreter = Interpreter::parse(&rules).unwrap();
    let interpreted = interpreter.interpret(&outer).unwrap();
    for expected in [
        "<AreaObjectManager>",
        "<FolderID>1</FolderID>",
        "<GameObjectIDCounter>0</GameObjectIDCounter>",
        "<NonGameObjectIDCounter>0</NonGameObjectIDCounter>",
        "<QueuedDeletes modtool-empty-attribute=\"true\" />",
        "<ByteCount>351</ByteCount>",
        "<None>2</None>",
        "<Data>",
        "<Content>",
    ] {
        assert!(
            interpreted.contains(expected),
            "missing {expected:?} in:\n{interpreted}"
        );
    }
    assert!(
        !interpreted.contains(&format!("{}</Data>", hex_encode(&real_nested))),
        "Data was not expanded into nested XML"
    );
    assert!(interpreted.contains("</Content>\n        </Data>"));

    let exported = interpreter.export(&interpreted).unwrap();
    let exported_nested = nested_data_of(&exported);
    assert_eq!(
        byte_count_of(&exported),
        real_nested.len() as i32,
        "ByteCount stays 351 after re-serialization"
    );
    assert_eq!(exported_nested.len(), 351);
    let exported_nested_doc = FileDbDocument::parse(&exported_nested).unwrap();
    assert_eq!(
        (
            exported_nested_doc.node_count,
            exported_nested_doc.tag_count,
            exported_nested_doc.attribute_count
        ),
        (19, 15, 4),
        "zero-length attributes must survive the nested round-trip"
    );
    assert_eq!(
        exported_nested_doc.to_hex_xml().unwrap(),
        real_nested_doc.to_hex_xml().unwrap(),
        "real nested tree must be semantically unchanged"
    );
    assert_eq!(
        interpreter.interpret(&exported).unwrap(),
        interpreted,
        "real nested interpret -> export -> interpret must be stable"
    );
}

#[test]
#[ignore = "heavy: interprets and re-exports the full 39 MB bundled Africa gamedata payload"]
fn full_bundled_africa_gamedata_interpret_export_round_trip() {
    let Some(root) = fixture_root() else {
        eprintln!("skipping heavy gamedata test: ModTool 5.5 distribution not present");
        return;
    };
    let archive_path = root.join("res/Sessions/Africa/Africa.a7t");
    if !archive_path.is_file() {
        eprintln!("skipping heavy gamedata test: Africa.a7t not present");
        return;
    }
    let archive = RdaArchive::open(&archive_path).unwrap();
    let payload = archive.read_entry(0).unwrap();
    assert_eq!(payload.len(), 38_986_837);
    let document = FileDbDocument::parse(&payload).unwrap();
    let rules = fs::read_to_string(root.join("bin/FileFormats/Island_Gamedata.xml")).unwrap();
    let interpreter = Interpreter::parse(&rules).unwrap();

    let interpreted_output = interpreter.interpret_with_report(&document).unwrap();
    assert!(
        interpreted_output.report.is_empty(),
        "the stock rules convert every Africa field: {:#?}",
        interpreted_output.report
    );
    let interpreted = interpreted_output.xml;
    assert!(interpreted.contains("<AreaObjectManager>"));
    assert!(interpreted.contains("<ByteCount>351</ByteCount>"));
    assert!(interpreted.contains("<QueuedDeletes modtool-empty-attribute=\"true\" />"));
    assert!(interpreted.contains("<HeightMap>"));
    assert!(!interpreted.contains("Delayed Construction"));
    drop(document);

    let exported_output = interpreter.export_with_report(&interpreted).unwrap();
    assert!(exported_output.report.is_empty());
    assert_eq!(exported_output.report.preserved_count(), 0);
    let exported = exported_output.document;
    let exported_nested = nested_data_of(&exported);
    assert_eq!(exported_nested.len(), 351);
    assert_eq!(byte_count_of(&exported), 351);
    let nested_doc = FileDbDocument::parse(&exported_nested).unwrap();
    assert_eq!(
        (
            nested_doc.node_count,
            nested_doc.tag_count,
            nested_doc.attribute_count
        ),
        (19, 15, 4)
    );
    let output_root = exported.root_tags().next().unwrap();
    assert_eq!(output_root.name, "GameSessionManager");
    assert_eq!(exported.node_count, 271);

    // Drop the large intermediate before the second interpretation.
    let exported_interpreted = interpreter.interpret(&exported).unwrap();
    assert_eq!(exported_interpreted, interpreted);
}

/// Real bundles whose nested `AreaManagerData/None/Data` blobs are much richer
/// than Africa's: Arctic is 184 KB (~28k nodes) and Trelawney 3.5 KB.
const RICH_NESTED_MAPS: &[(&str, usize)] = &[
    ("res/Sessions/Arctic/Arctic.a7t", 184_482),
    ("res/Sessions/Trelawney/trelawney.a7t", 3_509),
];

/// The stock `Island_Gamedata.xml` has no explicit rules for a few fields
/// present in the richer Arctic/Trelawney trees. FileDBReader tolerates those
/// per-node failures and leaves the hex text unchanged (covered by
/// `tests/interp_tolerance.rs`); this test-only extension adds the missing
/// rules so the real trees can also exercise *converted* nested explicit
/// fields. `bundled_rich_nested_blobs_round_trip_through_bundled_listtest_rules`
/// below covers the same trees with a stock bundled rule file.
fn extended_island_gamedata_rules(root: &Path) -> String {
    let mut rules = fs::read_to_string(root.join("bin/FileFormats/Island_Gamedata.xml")).unwrap();
    let close = rules.rfind("</Converts>").expect("closing Converts tag");
    rules.insert_str(
        close,
        r#"  <Converts>
    <Convert Path="//AmbientAreaName" Type="String" />
    <Convert Path="//EscortedObjectMetaID" Type="Int64" />
    <Convert Path="//Dragger" Type="Int64" />
    <Convert Path="//TargetBuildingID" Type="Int64" />
    <Convert Path="//TargetLoadingHarbour" Type="Int64" />
    <Convert Path="//KamikazeDecal" Type="Int64" />
    <Convert Path="//MetaID" Type="Int64" />
    <Convert Path="//Sellable/allowedBuyers" Type="Int16" Structure="List" />
  </Converts>
"#,
    );
    rules
}

#[test]
fn bundled_rich_nested_blobs_round_trip_through_bundled_listtest_rules() {
    let Some(root) = fixture_root() else {
        eprintln!("skipping rich-nested-blob test: ModTool 5.5 distribution not present");
        return;
    };
    // listtest.xml is a stock bundled interpreter with the same
    // InternalCompression path, no Default type and no conversions that touch
    // nested AreaManagerData fields. It therefore round-trips the complete
    // expanded tree and its unconverted hex fields.
    let rules = fs::read_to_string(root.join("bin/FileFormats/listtest.xml")).unwrap();
    let interpreter = Interpreter::parse(&rules).unwrap();
    for &(rel, expected_len) in RICH_NESTED_MAPS {
        if !root.join(rel).is_file() {
            eprintln!("skipping {rel}: archive not present");
            continue;
        }
        let (data, byte_count) = bundled_nested_blob(&root, rel);
        assert_eq!(data.len(), expected_len, "{rel}: real nested blob size");
        assert_eq!(
            i32::from_le_bytes(byte_count.clone().try_into().unwrap()),
            expected_len as i32,
            "{rel}: real ByteCount"
        );
        let original = FileDbDocument::parse(&data).unwrap();
        let outer = FileDbDocument::from_hex_xml(&outer_area_manager_xml(
            &hex_encode(&data),
            &hex_encode(&byte_count),
        ))
        .unwrap();
        let interpreted = interpreter.interpret(&outer).unwrap();
        assert!(interpreted.contains("<AreaObjectManager>"), "{rel}");
        assert!(interpreted.contains("<Content>"), "{rel}");
        assert!(
            interpreted.contains("<QueuedDeletes modtool-empty-attribute=\"true\" />"),
            "{rel}: zero-length nested attribute marker"
        );
        assert!(interpreted.contains("<Position>"), "{rel}");
        assert!(
            interpreted.contains("<GameObjectIDCounter>0000000000000000</GameObjectIDCounter>"),
            "{rel}: unconverted nested Int64 should remain hex"
        );
        assert!(
            !interpreted.contains(&format!("{}</Data>", hex_encode(&data))),
            "{rel}: Data was not expanded"
        );
        let exported = interpreter.export(&interpreted).unwrap();
        let exported_data = nested_data_of(&exported);
        assert_eq!(
            exported_data.len(),
            expected_len,
            "{rel}: nested size preserved"
        );
        assert_eq!(
            byte_count_of(&exported),
            expected_len as i32,
            "{rel}: ByteCount refreshed"
        );
        let exported_document = FileDbDocument::parse(&exported_data).unwrap();
        assert_eq!(
            exported_document.to_hex_xml().unwrap(),
            original.to_hex_xml().unwrap(),
            "{rel}: nested tree changed through interpret -> export"
        );
        assert_eq!(
            interpreter.interpret(&exported).unwrap(),
            interpreted,
            "{rel}: interpret -> export -> interpret must be stable"
        );
    }
}

#[test]
fn bundled_rich_nested_blobs_convert_with_extended_island_gamedata_rules() {
    let Some(root) = fixture_root() else {
        eprintln!(
            "skipping rich-nested-blob conversion test: ModTool 5.5 distribution not present"
        );
        return;
    };
    let interpreter = Interpreter::parse(&extended_island_gamedata_rules(&root)).unwrap();
    for &(rel, expected_len) in RICH_NESTED_MAPS {
        if !root.join(rel).is_file() {
            eprintln!("skipping {rel}: archive not present");
            continue;
        }
        let (data, byte_count) = bundled_nested_blob(&root, rel);
        let original = FileDbDocument::parse(&data).unwrap();
        let outer = FileDbDocument::from_hex_xml(&outer_area_manager_xml(
            &hex_encode(&data),
            &hex_encode(&byte_count),
        ))
        .unwrap();
        let interpreted = interpreter.interpret(&outer).unwrap();
        for expected in [
            "<AreaObjectManager>",
            "<Position>",
            "<Orientation>",
            "<GameObjectIDCounter>0</GameObjectIDCounter>",
            "<NonGameObjectIDCounter>0</NonGameObjectIDCounter>",
        ] {
            assert!(
                interpreted.contains(expected),
                "{rel}: missing {expected:?} in expanded interpreted XML"
            );
        }
        if rel.contains("Arctic") {
            for expected in [
                "<AmbientAreaName>DLC03_02</AmbientAreaName>",
                "<DyeColorDetail>",
            ] {
                assert!(
                    interpreted.contains(expected),
                    "{rel}: missing {expected:?} in expanded interpreted XML"
                );
            }
        } else {
            for expected in [
                "<Mesh>",
                "<HasElectricity>",
                "<allowedBuyers>",
                "<EscortedObjectMetaID>",
            ] {
                assert!(
                    interpreted.contains(expected),
                    "{rel}: missing {expected:?} in expanded interpreted XML"
                );
            }
        }
        assert!(
            !interpreted.contains(&format!("{}</Data>", hex_encode(&data))),
            "{rel}: Data was not expanded"
        );
        let exported = interpreter.export(&interpreted).unwrap();
        let exported_data = nested_data_of(&exported);
        assert_eq!(
            byte_count_of(&exported),
            expected_len as i32,
            "{rel}: ByteCount refreshed"
        );
        let exported_document = FileDbDocument::parse(&exported_data).unwrap();
        assert_eq!(
            exported_document.to_hex_xml().unwrap(),
            original.to_hex_xml().unwrap(),
            "{rel}: nested tree changed through interpret -> export"
        );
        assert_eq!(
            interpreter.interpret(&exported).unwrap(),
            interpreted,
            "{rel}: interpret -> export -> interpret must be stable"
        );
    }
}
