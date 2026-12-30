//! Per-node conversion tolerance for the typed FileDB interpreter.
//!
//! Recovered from the bundled FileDBReader (`XmlInterpreter.ConvertNodeSet`,
//! `BytesizeCheck`, `XmlExporter.ConvertNodeSet`, `ConverterFunctions`):
//! - each selected node is converted in its own `try/catch`; a failure logs and
//!   leaves the node untouched (normally its original raw hex) while the rest
//!   of the document, including descendants of a failed container, continues;
//! - nodes selected by an explicit rule are still excluded from `<Default>`
//!   even when their conversion failed, so a wrong-sized explicit type is not
//!   silently retried as the default type;
//! - `interpret` marks failed nodes `modtool-unconverted="true"` so export can
//!   preserve them; the original exporter has no provenance and would re-parse
//!   raw hex as the target type (or rebuild a failed container from converted
//!   children), which can shrink or corrupt fallback data.
//!
//! Real-fixture coverage uses the stock bundled `Island_Gamedata.xml`,
//! `Island_Gamedata_V2.xml` and `map_Gamedata.xml` on the Africa, Arctic and
//! Trelawney nested `AreaManagerData` blobs, plus an ignored heavy test over
//! the full Arctic/Trelawney payloads.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use modtool_formats::filedb::FileDbDocument;
use modtool_formats::filedb_interp::{
    ConversionFailure, ConversionReport, FallbackRule, Interpreter,
};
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

/// Wrap a nested `AreaManagerData/None/Data` blob in the same outer layout the
/// real gamedata payload uses.
fn outer_area_manager_xml(nested_hex: &str, byte_count_hex: &str) -> String {
    format!(
        "<Content>\n  <GameSessionManager>\n    <AreaManagerData>\n      <None>0200</None>\n      <None>\n        <ByteCount>{byte_count_hex}</ByteCount>\n        <Data>{nested_hex}</Data>\n      </None>\n    </AreaManagerData>\n  </GameSessionManager>\n</Content>\n"
    )
}

/// Read the real `gamedata.data` payload from a bundled `.a7t` and return the
/// raw nested `AreaManagerData/None/Data` blob plus its `ByteCount` bytes.
fn bundled_nested_blob(root: &Path, archive_rel: &str) -> Option<(Vec<u8>, Vec<u8>)> {
    if !root.join(archive_rel).is_file() {
        return None;
    }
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
    Some((
        none.child_attribute("Data").unwrap().to_vec(),
        none.child_attribute("ByteCount").unwrap().to_vec(),
    ))
}

/// Extract the nested `AreaManagerData/None/Data` bytes and decoded `ByteCount`
/// from an outer gamedata document.
fn nested_data_and_byte_count(document: &FileDbDocument) -> (Vec<u8>, i32) {
    let root = document.root_tags().next().expect("root tag");
    let area = root
        .child_tag("AreaManagerData")
        .expect("AreaManagerData tag");
    let none = area
        .child_tags()
        .find(|tag| tag.name == "None" && tag.child_attribute("Data").is_some())
        .expect("None tag with Data");
    let data = none
        .child_attribute("Data")
        .expect("Data attribute")
        .to_vec();
    let count = i32::from_le_bytes(
        none.child_attribute("ByteCount")
            .expect("ByteCount attribute")
            .try_into()
            .expect("ByteCount is an Int32"),
    );
    (data, count)
}

fn fallback_name_counts(report: &ConversionReport) -> BTreeMap<String, usize> {
    let mut counts = BTreeMap::new();
    for fallback in report.fallbacks() {
        *counts.entry(fallback.node_name.clone()).or_insert(0) += 1;
    }
    counts
}

fn find_fallback<'a>(
    report: &'a ConversionReport,
    node_path: &str,
) -> &'a modtool_formats::filedb_interp::ConversionFallback {
    report
        .fallbacks()
        .iter()
        .find(|fallback| fallback.node_path == node_path)
        .unwrap_or_else(|| {
            panic!(
                "missing fallback at {node_path}; got {:#?}",
                report.fallbacks()
            )
        })
}

fn sorted_paths<I, S>(paths: I) -> Vec<String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut paths: Vec<String> = paths
        .into_iter()
        .map(|path| path.as_ref().to_owned())
        .collect();
    paths.sort();
    paths
}

#[test]
fn explicit_and_default_failures_leave_nodes_untouched_and_round_trip() {
    // Raw FileDB attributes are bytes; `from_hex_xml` stores their hex.
    // - Small: explicit Int16 on 4 bytes -> wrong size; Default Int32 must not
    //   retry it (C# `FilterOut` excludes it even though conversion failed).
    // - BadEnum: Byte 2 has no enum entry (`RuntimeEnum.GetValue` throws).
    // - BadList: 3 bytes for an Int16 list; this port keeps the raw hex rather
    //   than the original `toSpan<T>` silently dropping the trailing byte.
    // - Group: Int16 on the concatenated child text (4 bytes) fails; the child
    //   Inner is still converted by its own rule.
    // - ShortDefault / Zero8: Default Int32 wrong-size failures.
    let original = FileDbDocument::from_hex_xml(
        "<Content>\n  <Root>\n    <Small>01000000</Small>\n    <BadEnum>02</BadEnum>\n    <BadList>010002</BadList>\n    <Group><Inner>01000000</Inner></Group>\n    <ShortDefault>0102</ShortDefault>\n    <Zero8>0000000000000000</Zero8>\n    <Good>07000000</Good>\n    <BoolWrong>01020304</BoolWrong>\n    <GoodBool>01</GoodBool>\n  </Root>\n</Content>\n",
    )
    .unwrap();
    let interpreter = Interpreter::parse(
        r#"
<Converts>
  <Default Type="Int32" />
  <Converts>
    <Convert Path="//Small" Type="Int16" />
    <Convert Path="//BadEnum" Type="Byte">
      <Enum>
        <Entry Value="1" Name="One" />
      </Enum>
    </Convert>
    <Convert Path="//BadList" Type="Int16" Structure="List" />
    <Convert Path="//Group" Type="Int16" />
    <Convert Path="//Inner" Type="Int32" />
    <Convert Path="//BoolWrong" Type="Boolean" />
    <Convert Path="//GoodBool" Type="Boolean" />
  </Converts>
</Converts>
"#,
    )
    .unwrap();

    let interpreted = interpreter.interpret_with_report(&original).unwrap();
    for expected in [
        "<Small modtool-unconverted=\"true\">01000000</Small>",
        "<BadEnum modtool-unconverted=\"true\">02</BadEnum>",
        "<BadList modtool-unconverted=\"true\">010002</BadList>",
        "<Group modtool-unconverted=\"true\">",
        "<Inner>1</Inner>",
        "<ShortDefault modtool-unconverted=\"true\">0102</ShortDefault>",
        "<Zero8 modtool-unconverted=\"true\">0000000000000000</Zero8>",
        "<Good>7</Good>",
        "<BoolWrong modtool-unconverted=\"true\">01020304</BoolWrong>",
        "<GoodBool>True</GoodBool>",
    ] {
        assert!(
            interpreted.xml.contains(expected),
            "missing {expected:?} in:\n{}",
            interpreted.xml
        );
    }
    assert!(
        !interpreted.xml.contains("<Small>1</Small>"),
        "a failed explicit conversion must not be retried by <Default>:\n{}",
        interpreted.xml
    );
    assert_eq!(
        interpreted
            .xml
            .matches("modtool-unconverted=\"true\"")
            .count(),
        7,
        "every failed node must carry the reversible marker:\n{}",
        interpreted.xml
    );

    let report = &interpreted.report;
    assert_eq!(report.len(), 7);
    assert_eq!(report.default_count(), 2);
    assert!(report.preserved().is_empty());
    assert_eq!(report.count_for_rule("//Small"), 1);
    assert_eq!(report.count_for_rule("//Group"), 1);
    assert_eq!(report.count_for_rule("//BoolWrong"), 1);
    assert_eq!(report.count_for_rule("//Good"), 0);

    let small = find_fallback(report, "/Root/Small");
    assert_eq!(small.rule, FallbackRule::Convert("//Small".into()));
    assert_eq!(small.target_type, "Int16");
    assert_eq!(small.value, "01000000");
    assert_eq!(
        small.failure,
        ConversionFailure::WrongByteSize {
            expected_hex_chars: 4,
            found_hex_chars: 8,
        }
    );

    let bad_enum = find_fallback(report, "/Root/BadEnum");
    assert_eq!(bad_enum.rule, FallbackRule::Convert("//BadEnum".into()));
    assert_eq!(bad_enum.target_type, "Byte");
    assert_eq!(bad_enum.value, "02");
    assert_eq!(
        bad_enum.failure,
        ConversionFailure::UnknownEnumValue { value: "2".into() }
    );

    let bad_list = find_fallback(report, "/Root/BadList");
    assert_eq!(bad_list.rule, FallbackRule::Convert("//BadList".into()));
    assert_eq!(bad_list.target_type, "Int16");
    assert_eq!(bad_list.value, "010002");
    assert!(matches!(
        &bad_list.failure,
        ConversionFailure::InvalidValue(reason) if reason.contains("not a multiple")
    ));

    // Failed container: value recorded is the concatenated InnerText, and the
    // node stays an element carrying its (later converted) child.
    let group = find_fallback(report, "/Root/Group");
    assert_eq!(group.rule, FallbackRule::Convert("//Group".into()));
    assert_eq!(group.node_name, "Group");
    assert_eq!(group.target_type, "Int16");
    assert_eq!(group.value, "01000000");
    assert_eq!(
        group.failure,
        ConversionFailure::WrongByteSize {
            expected_hex_chars: 4,
            found_hex_chars: 8,
        }
    );

    let short_default = find_fallback(report, "/Root/ShortDefault");
    assert_eq!(short_default.rule, FallbackRule::Default);
    assert_eq!(short_default.target_type, "Int32");
    assert_eq!(short_default.value, "0102");
    assert_eq!(
        short_default.failure,
        ConversionFailure::WrongByteSize {
            expected_hex_chars: 8,
            found_hex_chars: 4,
        }
    );

    // The original `BytesizeCheck` special-cases Boolean to exactly 2 hex chars.
    let bool_wrong = find_fallback(report, "/Root/BoolWrong");
    assert_eq!(bool_wrong.rule, FallbackRule::Convert("//BoolWrong".into()));
    assert_eq!(bool_wrong.target_type, "Boolean");
    assert_eq!(bool_wrong.value, "01020304");
    assert_eq!(
        bool_wrong.failure,
        ConversionFailure::WrongByteSize {
            expected_hex_chars: 2,
            found_hex_chars: 8,
        }
    );

    let zero8 = find_fallback(report, "/Root/Zero8");
    assert_eq!(zero8.rule, FallbackRule::Default);
    assert_eq!(zero8.value, "0000000000000000");
    assert_eq!(
        zero8.failure,
        ConversionFailure::WrongByteSize {
            expected_hex_chars: 8,
            found_hex_chars: 16,
        }
    );
    assert!(
        report
            .fallbacks()
            .iter()
            .all(|fallback| fallback.node_name != "Good"),
        "successful conversions must not be reported"
    );

    // Export preserves every marked node (including the failed container), so
    // `Zero8` stays 8 bytes and `Group` keeps its converted Inner child.
    let exported = interpreter.export_with_report(&interpreted.xml).unwrap();
    assert!(exported.report.is_empty(), "{:#?}", exported.report);
    assert_eq!(exported.report.preserved_count(), 7);
    assert_eq!(
        exported.report.preserved(),
        [
            "/Root/Small",
            "/Root/BadEnum",
            "/Root/BadList",
            "/Root/Group",
            "/Root/ShortDefault",
            "/Root/Zero8",
            "/Root/BoolWrong",
        ]
    );
    assert_eq!(exported.document.node_count, original.node_count);
    assert_eq!(
        exported.document.to_hex_xml().unwrap(),
        original.to_hex_xml().unwrap(),
        "interpret -> export must preserve every value, fallback and container"
    );
    assert_eq!(
        interpreter.interpret(&exported.document).unwrap(),
        interpreted.xml,
        "interpret -> export -> interpret must be stable"
    );
}

#[test]
fn unmarked_interpreted_xml_matches_original_export_tolerance_and_shows_legacy_hazard() {
    // Interpreted XML produced by the original FileDBReader has no provenance
    // markers. Export then behaves like the original: values that fail to parse
    // as the target type are left unchanged, but a fallback hex string that
    // *looks like* a decimal integer is re-encoded. `0000000000000000` under
    // <Default Type="Int32"> parses as 0 and shrinks from 8 bytes to 4. This is
    // the old-exporter limitation that `modtool-unconverted` avoids for our own
    // tolerant output.
    let interpreter = Interpreter::parse(
        r#"
<Converts>
  <Default Type="Int32" />
  <Converts>
    <Convert Path="//ExplicitHex" Type="Int32" />
  </Converts>
</Converts>
"#,
    )
    .unwrap();
    let foreign_xml = "<Content><Root><Zero8>0000000000000000</Zero8><Hexish>DEADBEEF</Hexish><ExplicitHex>DEADBEEF</ExplicitHex></Root></Content>";

    let exported = interpreter.export_with_report(foreign_xml).unwrap();
    // ExplicitHex fails as Int32 (and is excluded from Default); Hexish fails
    // in the Default pass. Both stay valid 4-byte hex. Zero8 "succeeds".
    assert_eq!(exported.report.len(), 2);
    assert_eq!(exported.report.default_count(), 1);
    assert_eq!(exported.report.preserved_count(), 0);

    let explicit = find_fallback(&exported.report, "/Root/ExplicitHex");
    assert_eq!(explicit.rule, FallbackRule::Convert("//ExplicitHex".into()));
    assert_eq!(explicit.value, "DEADBEEF");
    assert_eq!(explicit.target_type, "Int32");
    assert!(matches!(
        explicit.failure,
        ConversionFailure::InvalidValue(_)
    ));
    let hexish = find_fallback(&exported.report, "/Root/Hexish");
    assert_eq!(hexish.rule, FallbackRule::Default);
    assert_eq!(hexish.value, "DEADBEEF");
    assert!(matches!(hexish.failure, ConversionFailure::InvalidValue(_)));

    let root = exported.document.root_tags().next().unwrap();
    assert_eq!(
        root.child_attribute("Zero8").unwrap(),
        0i32.to_le_bytes(),
        "legacy exporter re-parsed fallback hex as decimal and shrank 8 bytes to 4"
    );
    assert_eq!(
        root.child_attribute("Hexish").unwrap(),
        [0xDE, 0xAD, 0xBE, 0xEF]
    );
    assert_eq!(
        root.child_attribute("ExplicitHex").unwrap(),
        [0xDE, 0xAD, 0xBE, 0xEF]
    );

    // Marking the same fallback keeps it at 8 bytes, as `interpret` now does.
    let marked_xml = "<Content><Root><Zero8 modtool-unconverted=\"true\">0000000000000000</Zero8></Root></Content>";
    let preserved = interpreter.export_with_report(marked_xml).unwrap();
    assert_eq!(preserved.report.preserved_count(), 1);
    assert!(preserved.report.is_empty());
    let root = preserved.document.root_tags().next().unwrap();
    assert_eq!(root.child_attribute("Zero8").unwrap().len(), 8);
}

struct NestedCase {
    interpreter: &'static str,
    archive: &'static str,
    fallbacks: usize,
    default_fallbacks: usize,
    names: &'static [(&'static str, usize)],
}

const NESTED_CASES: &[NestedCase] = &[
    NestedCase {
        interpreter: "Island_Gamedata.xml",
        archive: "res/Sessions/Africa/Africa.a7t",
        fallbacks: 0,
        default_fallbacks: 0,
        names: &[],
    },
    NestedCase {
        interpreter: "Island_Gamedata.xml",
        archive: "res/Sessions/Arctic/Arctic.a7t",
        fallbacks: 1,
        default_fallbacks: 1,
        names: &[("AmbientAreaName", 1)],
    },
    NestedCase {
        interpreter: "Island_Gamedata.xml",
        archive: "res/Sessions/Trelawney/trelawney.a7t",
        fallbacks: 14,
        default_fallbacks: 14,
        names: &[
            ("Dragger", 2),
            ("EscortedObjectMetaID", 2),
            ("KamikazeDecal", 2),
            ("MetaID", 2),
            ("TargetBuildingID", 2),
            ("TargetLoadingHarbour", 2),
            ("allowedBuyers", 2),
        ],
    },
    NestedCase {
        interpreter: "Island_Gamedata_V2.xml",
        archive: "res/Sessions/Africa/Africa.a7t",
        fallbacks: 0,
        default_fallbacks: 0,
        names: &[],
    },
    NestedCase {
        interpreter: "Island_Gamedata_V2.xml",
        archive: "res/Sessions/Arctic/Arctic.a7t",
        fallbacks: 1,
        default_fallbacks: 1,
        names: &[("AmbientAreaName", 1)],
    },
    NestedCase {
        interpreter: "Island_Gamedata_V2.xml",
        archive: "res/Sessions/Trelawney/trelawney.a7t",
        fallbacks: 14,
        default_fallbacks: 14,
        names: &[
            ("Dragger", 2),
            ("EscortedObjectMetaID", 2),
            ("KamikazeDecal", 2),
            ("MetaID", 2),
            ("TargetBuildingID", 2),
            ("TargetLoadingHarbour", 2),
            ("allowedBuyers", 2),
        ],
    },
    NestedCase {
        interpreter: "map_Gamedata.xml",
        archive: "res/Sessions/Africa/Africa.a7t",
        fallbacks: 0,
        default_fallbacks: 0,
        names: &[],
    },
    NestedCase {
        interpreter: "map_Gamedata.xml",
        archive: "res/Sessions/Arctic/Arctic.a7t",
        fallbacks: 7,
        default_fallbacks: 7,
        names: &[("AmbientAreaName", 1), ("None", 6)],
    },
    NestedCase {
        interpreter: "map_Gamedata.xml",
        archive: "res/Sessions/Trelawney/trelawney.a7t",
        fallbacks: 2,
        default_fallbacks: 2,
        names: &[("EscortedObjectMetaID", 2)],
    },
];

#[test]
fn stock_interpreters_tolerate_real_nested_blobs_and_round_trip() {
    let Some(root) = fixture_root() else {
        eprintln!("skipping real-nested-blob tolerance test: ModTool 5.5 distribution not present");
        return;
    };
    let mut tested = 0;
    for case in NESTED_CASES {
        let Some((data, byte_count)) = bundled_nested_blob(&root, case.archive) else {
            eprintln!(
                "skipping {} / {}: archive not present",
                case.interpreter, case.archive
            );
            continue;
        };
        let original_nested = FileDbDocument::parse(&data).unwrap();
        let outer = FileDbDocument::from_hex_xml(&outer_area_manager_xml(
            &hex_encode(&data),
            &hex_encode(&byte_count),
        ))
        .unwrap();
        let rules =
            fs::read_to_string(root.join("bin/FileFormats").join(case.interpreter)).unwrap();
        let interpreter = Interpreter::parse(&rules).unwrap();

        let interpreted = interpreter
            .interpret_with_report(&outer)
            .unwrap_or_else(|error| {
                panic!(
                    "{} on {} must interpret with per-node tolerance: {error}",
                    case.interpreter, case.archive
                )
            });
        let label = format!("{} on {}", case.interpreter, case.archive);
        assert_eq!(
            interpreted.report.len(),
            case.fallbacks,
            "{label}: fallback count"
        );
        assert_eq!(
            interpreted.report.default_count(),
            case.default_fallbacks,
            "{label}: default-pass fallback count"
        );
        let expected_names: BTreeMap<String, usize> = case
            .names
            .iter()
            .map(|&(name, count)| (name.to_owned(), count))
            .collect();
        assert_eq!(
            fallback_name_counts(&interpreted.report),
            expected_names,
            "{label}: fallback node names"
        );
        for fallback in interpreted.report.fallbacks() {
            assert_eq!(fallback.rule, FallbackRule::Default, "{label}");
            assert_eq!(fallback.target_type, "Int32", "{label}");
            assert!(
                matches!(
                    fallback.failure,
                    ConversionFailure::WrongByteSize {
                        expected_hex_chars: 8,
                        ..
                    }
                ),
                "{label}: unexpected failure at {}: {:?}",
                fallback.node_path,
                fallback.failure
            );
        }
        assert_eq!(
            interpreted
                .xml
                .matches("modtool-unconverted=\"true\"")
                .count(),
            case.fallbacks,
            "{label}: rendered fallback markers"
        );
        assert!(
            !interpreted
                .xml
                .contains(&format!("{}</Data>", hex_encode(&data))),
            "{label}: Data was not expanded into nested XML"
        );
        assert!(interpreted.xml.contains("<AreaObjectManager>"), "{label}");

        if case.fallbacks == 0 {
            assert!(
                !interpreted.xml.contains("modtool-unconverted"),
                "{label}: unexpected fallback marker"
            );
            assert!(
                interpreted.xml.contains("<ByteCount>351</ByteCount>"),
                "{label}"
            );
        }
        if case.interpreter == "Island_Gamedata.xml"
            && case.archive == "res/Sessions/Arctic/Arctic.a7t"
        {
            let fallback = find_fallback(
                &interpreted.report,
                "/GameSessionManager/AreaManagerData/None[2]/Data/Content/AreaObjectManager/EditorObject/objects/None[1]/AmbientArea/AmbientAreaName",
            );
            assert_eq!(fallback.node_name, "AmbientAreaName");
            assert_eq!(fallback.value, "44004C004300300033005F0030003200");
            assert_eq!(
                fallback.failure,
                ConversionFailure::WrongByteSize {
                    expected_hex_chars: 8,
                    found_hex_chars: 32,
                }
            );
            assert!(interpreted
                .xml
                .contains("<AmbientAreaName modtool-unconverted=\"true\">44004C004300300033005F0030003200</AmbientAreaName>"));
        }
        if case.interpreter == "Island_Gamedata.xml"
            && case.archive == "res/Sessions/Trelawney/trelawney.a7t"
        {
            assert!(interpreted
                .xml
                .contains("<EscortedObjectMetaID modtool-unconverted=\"true\">0000000000000000</EscortedObjectMetaID>"));
            assert!(interpreted
                .xml
                .contains("<allowedBuyers modtool-unconverted=\"true\">303030303031313131313131313131313131313131313131313131313131313131313131313131313131313131313131313131313131313131313131313131313131313131313131313131313131</allowedBuyers>"));
        }

        let exported = interpreter
            .export_with_report(&interpreted.xml)
            .unwrap_or_else(|error| panic!("{label}: export failed: {error}"));
        assert!(
            exported.report.is_empty(),
            "{label}: marked fallbacks must not fail export: {:#?}",
            exported.report
        );
        assert_eq!(
            exported.report.preserved_count(),
            case.fallbacks,
            "{label}: preserved fallback count"
        );
        let mut interpret_paths: Vec<String> = interpreted
            .report
            .fallbacks()
            .iter()
            .map(|fallback| fallback.node_path.clone())
            .collect();
        interpret_paths.sort();
        assert_eq!(
            sorted_paths(exported.report.preserved()),
            interpret_paths,
            "{label}"
        );

        let (exported_data, exported_count) = nested_data_and_byte_count(&exported.document);
        assert_eq!(
            exported_data.len(),
            data.len(),
            "{label}: nested blob size changed"
        );
        assert_eq!(exported_count, data.len() as i32, "{label}: ByteCount");
        let exported_nested = FileDbDocument::parse(&exported_data).unwrap();
        assert_eq!(
            exported_nested.to_hex_xml().unwrap(),
            original_nested.to_hex_xml().unwrap(),
            "{label}: nested tree changed through interpret -> export"
        );
        assert_eq!(
            interpreter.interpret(&exported.document).unwrap(),
            interpreted.xml,
            "{label}: interpret -> export -> interpret must be stable"
        );
        tested += 1;
    }
    if tested == 0 {
        eprintln!("skipping real-nested-blob tolerance test: no bundled archives present");
    }
}

struct FullCase {
    interpreter: &'static str,
    archive: &'static str,
    fallbacks: usize,
    default_fallbacks: usize,
    explicit_rules: &'static [(&'static str, usize)],
}

/// Real full session payloads. `Island_Gamedata` fails only the `<Default>`
/// Int32 pass on a few nodes; `map_Gamedata` on Trelawney additionally fails
/// one `//id` Int16 and seven `//ID` Int64 rules, which proves that failed
/// explicit rules stay excluded from the default pass in real data.
const FULL_CASES: &[FullCase] = &[
    FullCase {
        interpreter: "Island_Gamedata.xml",
        archive: "res/Sessions/Arctic/Arctic.a7t",
        fallbacks: 2,
        default_fallbacks: 2,
        explicit_rules: &[],
    },
    FullCase {
        interpreter: "Island_Gamedata.xml",
        archive: "res/Sessions/Trelawney/trelawney.a7t",
        fallbacks: 43,
        default_fallbacks: 43,
        explicit_rules: &[],
    },
    FullCase {
        interpreter: "map_Gamedata.xml",
        archive: "res/Sessions/Arctic/Arctic.a7t",
        fallbacks: 11,
        default_fallbacks: 11,
        explicit_rules: &[],
    },
    FullCase {
        interpreter: "map_Gamedata.xml",
        archive: "res/Sessions/Trelawney/trelawney.a7t",
        fallbacks: 950,
        default_fallbacks: 942,
        explicit_rules: &[("//id", 1), ("//ID", 7)],
    },
];

#[test]
#[ignore = "heavy: interprets and re-exports full 42 MB Arctic and 42 MB Trelawney gamedata payloads"]
fn full_bundled_arctic_and_trelawney_stock_interpreters_tolerate_and_round_trip() {
    let Some(root) = fixture_root() else {
        eprintln!(
            "skipping heavy full-document tolerance test: ModTool 5.5 distribution not present"
        );
        return;
    };
    for case in FULL_CASES {
        if !root.join(case.archive).is_file() {
            eprintln!(
                "skipping {} / {}: archive not present",
                case.interpreter, case.archive
            );
            continue;
        }
        let archive = RdaArchive::open(root.join(case.archive)).unwrap();
        let payload = archive.read_entry(0).unwrap();
        let original = FileDbDocument::parse(&payload).unwrap();
        let (original_data, original_count) = nested_data_and_byte_count(&original);
        assert_eq!(original_count, original_data.len() as i32);
        let rules =
            fs::read_to_string(root.join("bin/FileFormats").join(case.interpreter)).unwrap();
        let interpreter = Interpreter::parse(&rules).unwrap();
        let label = format!("{} on {}", case.interpreter, case.archive);

        let interpreted = interpreter
            .interpret_with_report(&original)
            .unwrap_or_else(|error| {
                panic!("{label}: full document must interpret with per-node tolerance: {error}")
            });
        drop(original);
        assert_eq!(interpreted.report.len(), case.fallbacks, "{label}");
        assert_eq!(
            interpreted.report.default_count(),
            case.default_fallbacks,
            "{label}"
        );
        for &(rule_path, expected) in case.explicit_rules {
            assert_eq!(
                interpreted.report.count_for_rule(rule_path),
                expected,
                "{label}: {rule_path}"
            );
        }
        for fallback in interpreted.report.fallbacks() {
            assert!(
                matches!(fallback.failure, ConversionFailure::WrongByteSize { .. }),
                "{label}: unexpected failure at {}: {:?}",
                fallback.node_path,
                fallback.failure
            );
            match &fallback.rule {
                FallbackRule::Default => assert_eq!(fallback.target_type, "Int32", "{label}"),
                FallbackRule::Convert(path) => {
                    let expected_type = match path.as_str() {
                        "//id" => "Int16",
                        "//ID" => "Int64",
                        other => panic!("{label}: unexpected explicit fallback rule {other}"),
                    };
                    assert_eq!(fallback.target_type, expected_type, "{label}");
                }
            }
        }
        assert_eq!(
            interpreted
                .xml
                .matches("modtool-unconverted=\"true\"")
                .count(),
            case.fallbacks,
            "{label}: rendered fallback markers"
        );

        match (case.interpreter, case.archive) {
            ("Island_Gamedata.xml", "res/Sessions/Arctic/Arctic.a7t") => {
                let fog = find_fallback(
                    &interpreted.report,
                    "/GameSessionManager/SessionSettings/HasFogOfWarGrid",
                );
                assert_eq!(fog.value, "01");
                assert_eq!(
                    fog.failure,
                    ConversionFailure::WrongByteSize {
                        expected_hex_chars: 8,
                        found_hex_chars: 2,
                    }
                );
                assert!(interpreted.report.fallbacks().iter().any(|fallback| {
                    fallback.node_name == "AmbientAreaName"
                        && fallback.value == "44004C004300300033005F0030003200"
                }));
            }
            ("Island_Gamedata.xml", "res/Sessions/Trelawney/trelawney.a7t") => {
                assert!(interpreted.report.fallbacks().iter().any(|fallback| {
                    fallback.node_name == "EscortedObjectMetaID"
                        && fallback.value == "0000000000000000"
                }));
                assert!(
                    interpreted
                        .report
                        .fallbacks()
                        .iter()
                        .any(|fallback| fallback.node_path.contains("KeyframeTypeVisibility/None"))
                );
            }
            ("map_Gamedata.xml", "res/Sessions/Arctic/Arctic.a7t") => {
                let vegetation = interpreted
                    .report
                    .fallbacks()
                    .iter()
                    .find(|fallback| fallback.node_name == "VegetationPropSetName")
                    .expect("VegetationPropSetName fallback");
                assert_eq!(vegetation.value, "417263746963");
                let id = interpreted
                    .report
                    .fallbacks()
                    .iter()
                    .find(|fallback| {
                        fallback.node_path == "/GameSessionManager/SessionSettings/HasFogOfWarGrid"
                    })
                    .expect("HasFogOfWarGrid fallback");
                assert_eq!(id.value, "01");
            }
            ("map_Gamedata.xml", "res/Sessions/Trelawney/trelawney.a7t") => {
                let id_rule = interpreted
                    .report
                    .fallbacks()
                    .iter()
                    .find(|fallback| fallback.rule == FallbackRule::Convert("//id".into()))
                    .expect("//id fallback");
                assert_eq!(
                    id_rule.node_path,
                    "/GameSessionManager/CameraSequenceManager/Sequence[3]/Asset/id"
                );
                assert_eq!(id_rule.value, "06000000");
                assert_eq!(id_rule.target_type, "Int16");
                assert_eq!(
                    id_rule.failure,
                    ConversionFailure::WrongByteSize {
                        expected_hex_chars: 4,
                        found_hex_chars: 8,
                    }
                );
                let id64 = interpreted
                    .report
                    .fallbacks()
                    .iter()
                    .find(|fallback| fallback.rule == FallbackRule::Convert("//ID".into()))
                    .expect("//ID fallback");
                assert_eq!(
                    id64.node_path,
                    "/GameSessionManager/CameraSequenceManager/Sequence[1]/SequenceAction/Action/ID"
                );
                assert_eq!(id64.value, "02000000");
                assert_eq!(id64.target_type, "Int64");
                assert_eq!(
                    id64.failure,
                    ConversionFailure::WrongByteSize {
                        expected_hex_chars: 16,
                        found_hex_chars: 8,
                    }
                );
            }
            _ => {}
        }

        let exported = interpreter
            .export_with_report(&interpreted.xml)
            .unwrap_or_else(|error| panic!("{label}: export failed: {error}"));
        assert!(
            exported.report.is_empty(),
            "{label}: marked fallbacks must not fail export: {:#?}",
            exported.report
        );
        assert_eq!(
            exported.report.preserved_count(),
            case.fallbacks,
            "{label}: preserved fallback count"
        );
        let mut interpret_paths: Vec<String> = interpreted
            .report
            .fallbacks()
            .iter()
            .map(|fallback| fallback.node_path.clone())
            .collect();
        interpret_paths.sort();
        assert_eq!(
            sorted_paths(exported.report.preserved()),
            interpret_paths,
            "{label}"
        );

        let (exported_data, exported_count) = nested_data_and_byte_count(&exported.document);
        assert_eq!(exported_data.len(), original_data.len(), "{label}");
        assert_eq!(exported_count, original_data.len() as i32, "{label}");
        let original_nested = FileDbDocument::parse(&original_data).unwrap();
        let exported_nested = FileDbDocument::parse(&exported_data).unwrap();
        assert_eq!(
            exported_nested.to_hex_xml().unwrap(),
            original_nested.to_hex_xml().unwrap(),
            "{label}: nested tree changed through interpret -> export"
        );
        assert_eq!(
            interpreter.interpret(&exported.document).unwrap(),
            interpreted.xml,
            "{label}: interpret -> export -> interpret must be stable"
        );
    }
}
