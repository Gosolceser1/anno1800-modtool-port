//! Anno 1800 ModOps compatibility lint and `mods check` tests.
//!
//! References:
//! * <https://jakobharder.github.io/anno-mod-loader/modops/>
//! * <https://jakobharder.github.io/anno-mod-loader/annomod/#check-mods>

use std::fs;
use std::path::PathBuf;

use modtool_mods::{
    ASSETS_XML_RELATIVE_PATH, CheckSeverity, CompatSeverity, GuidRangeDeclaration,
    GuidRangeRegistry, ModInfo, ModOpsDocument, check_anno_1800, check_mod_path,
};

fn registry() -> Option<GuidRangeRegistry> {
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../_research/guid-ranges/1800-guids.md");
    path.is_file()
        .then(|| GuidRangeRegistry::load_markdown(&path, 7).expect("registry parses"))
}

fn codes(modops: &ModOpsDocument) -> Vec<&'static str> {
    check_anno_1800(modops)
        .into_iter()
        .map(|finding| finding.code)
        .collect()
}

#[test]
fn legacy_1800_modops_and_supported_control_flow_pass_cleanly() {
    let document = ModOpsDocument::parse(
        r#"<?xml version="1.0"?>
<ModOps>
  <ModOp GUID="1010253" Type="Replace" Path="/">
    <Asset><Template>Product</Template><Values><Standard><GUID>1010253</GUID><Name>x</Name></Standard></Values></Asset>
  </ModOp>
  <ModOp GUID="114341" Type="addNextSibling">
    <Asset><Template>Product</Template><Values><Standard><GUID>2000100000</GUID><Name>new</Name></Standard></Values></Asset>
  </ModOp>
  <ModOp Type="merge" GUID="123" Path="/Values/Standard/Name" Content="@456/Standard/Name">
    <Name><ModOpContent /></Name>
  </ModOp>
  <ModOp GUID="123" Type="remove" Path="/Values/Cost" AllowNoMatch="1" />
  <Group Condition="@123" Skip="0">
    <ModOp Type="merge" Path="@123/Standard">
      <Standard><Name>y</Name></Standard>
    </ModOp>
  </Group>
  <Include File="feature.include.xml" />
</ModOps>
"#,
    )
    .expect("parses");
    assert_eq!(check_anno_1800(&document), Vec::new());
}

#[test]
fn anno_117_2070_only_features_are_flagged_for_1800() {
    let document = ModOpsDocument::parse(
        r#"<ModOps>
  <ModOp Replace="Standard/Name"><Name>x</Name></ModOp>
  <ModOp Property="FactoryBase" Merge=".[FarmType='PlantFarm']">
    <FactoryBase />
  </ModOp>
  <ModOp Append="@123/ConstructionCategory/BuildingList/Item[Building='1000178']">
    <Item><Building>123</Building></Item>
  </ModOp>
  <Group Condition="@123/List/Item" MaxRepeat="10" Add="Standard">
    <ModOp Type="merge" Path="/Values/Standard" />
  </Group>
  <ModOp GUID="1" Type="merge" Path="/Values/X">
    <Item><ModValue Insert="@2/A" /></Item>
  </ModOp>
  <ModOp GUID="1" Type="merge" Path="/Values/Y">
    <Item><ModItem Merge="Product"><Product>1</Product></ModItem></Item>
  </ModOp>
  <ModOp GUID="1" Type="merge" Path="/Values/Z">
    <Z><ModValueContent /></Z>
  </ModOp>
  <Asset><Template>Product</Template><Values /></Asset>
  <ModOp GUID="1" Type="explode" Path="/Values/Q" />
</ModOps>
"#,
    )
    .expect("parses");
    let findings = check_anno_1800(&document);
    let has = |code: &str, severity: CompatSeverity| {
        findings
            .iter()
            .any(|finding| finding.code == code && finding.severity == severity)
    };
    assert!(has("short_op_1800", CompatSeverity::Error));
    assert!(has("property_lookup_1800", CompatSeverity::Error));
    assert!(has("maxrepeat_1800", CompatSeverity::Error));
    assert!(has("modvalue_1800", CompatSeverity::Error));
    assert!(has("moditem_1800", CompatSeverity::Error));
    assert!(has("modvaluecontent_1800", CompatSeverity::Error));
    assert!(has("asset_without_modop", CompatSeverity::Error));
    assert!(has("unknown_type", CompatSeverity::Warning));
    // Missing Type (and no short form) is an error.
    let missing = ModOpsDocument::parse(r#"<ModOps><ModOp GUID="1" Path="/Values/X" /></ModOps>"#)
        .expect("parses");
    assert_eq!(codes(&missing), vec!["missing_type"]);
    // Legacy ops with neither Path nor GUID produce a warning.
    let empty =
        ModOpsDocument::parse(r#"<ModOps><ModOp Type="merge" /></ModOps>"#).expect("parses");
    let findings = check_anno_1800(&empty);
    assert_eq!(findings.len(), 1);
    assert_eq!(findings[0].code, "missing_path");
    assert_eq!(findings[0].severity, CompatSeverity::Warning);
}

fn write_mod(root: &std::path::Path, modinfo: Option<&str>, assets: &str) {
    let assets_path = root.join(ASSETS_XML_RELATIVE_PATH);
    fs::create_dir_all(assets_path.parent().unwrap()).unwrap();
    fs::write(&assets_path, assets).unwrap();
    if let Some(modinfo) = modinfo {
        fs::write(root.join("modinfo.json"), modinfo).unwrap();
    }
}

#[test]
fn check_mod_folder_applies_modinfo_modops_and_guid_rules() {
    let Some(registry) = registry() else {
        eprintln!("SKIP: GUID range snapshot missing");
        return;
    };
    let temp = tempfile::tempdir().unwrap();

    // Clean mod: registered Vadim GUID + valid modinfo.
    let good = temp.path().join("GoodMod");
    let good_info = ModInfo::new("good-mod-vadim", "1.0.0", "Items", "Good Mod")
        .with_creator("Vadim")
        .with_description_english("A good mod.");
    write_mod(
        &good,
        Some(&good_info.to_json_string().unwrap()),
        r#"<?xml version="1.0"?>
<ModOps>
  <ModOp GUID="191388" Type="addNextSibling">
    <Asset><Template>GuildhouseItem</Template><Values><Standard><GUID>2000100000</GUID><Name>good</Name></Standard></Values></Asset>
  </ModOp>
</ModOps>
"#,
    );
    let report = check_mod_path(&good, Some(&registry));
    assert!(report.is_ok(), "{:?}", report.findings);
    assert_eq!(report.errors(), 0);
    assert_eq!(report.warnings(), 0, "{:?}", report.findings);
    assert_eq!(report.operations, 1);
    assert_eq!(report.guids_used, vec![2_000_100_000]);
    assert_eq!(
        report.modinfo.as_ref().map(|info| info.mod_id.as_str()),
        Some("good-mod-vadim")
    );
    // Also works when pointed directly at modinfo.json or assets.xml.
    let by_info = check_mod_path(&good.join("modinfo.json"), Some(&registry));
    assert!(by_info.is_ok());
    assert_eq!(by_info.root, good);
    let by_assets = check_mod_path(&good.join(ASSETS_XML_RELATIVE_PATH), Some(&registry));
    assert!(by_assets.is_ok());
    assert_eq!(by_assets.root, good);

    // Legacy 1.4e9 GUID + modern-only ModOp features are reported.
    let bad = temp.path().join("BadMod");
    let bad_info = ModInfo::new("bad-mod-vadim", "1.0.0", "Items", "Bad Mod").with_creator("Vadim");
    write_mod(
        &bad,
        Some(&bad_info.to_json_string().unwrap()),
        r#"<ModOps>
  <ModOp GUID="191388" Type="addNextSibling">
    <Asset><Template>GuildhouseItem</Template><Values><Standard><GUID>1400000000</GUID><Name>legacy</Name></Standard></Values></Asset>
  </ModOp>
  <ModOp Replace="Standard/Name"><Name>x</Name></ModOp>
</ModOps>
"#,
    );
    let report = check_mod_path(&bad, Some(&registry));
    assert!(!report.is_ok());
    let policy: Vec<&str> = report
        .findings
        .iter()
        .filter(|finding| finding.code == "guid_policy")
        .map(|finding| finding.message.as_str())
        .collect();
    assert_eq!(policy.len(), 1, "{:?}", report.findings);
    assert!(policy[0].contains("1400000000") && policy[0].contains("Pawel Malecki"));
    assert!(
        report
            .findings
            .iter()
            .any(|finding| finding.code == "short_op_1800"
                && finding.severity == CheckSeverity::Error)
    );

    // Missing modinfo is a warning; personal-use GUID and invalid modinfo are errors.
    let missing_info = temp.path().join("LegacyMod");
    write_mod(
        &missing_info,
        None,
        r#"<ModOps><ModOp GUID="191388" Type="addNextSibling"><Asset><Template>GuildhouseItem</Template><Values><Standard><GUID>2000100000</GUID><Name>x</Name></Standard></Values></Asset></ModOp></ModOps>"#,
    );
    let report = check_mod_path(&missing_info, None);
    assert!(
        report
            .findings
            .iter()
            .any(|finding| finding.code == "modinfo_missing"
                && finding.severity == CheckSeverity::Warning)
    );
    // CreatorName missing -> publication error for the asset definition.
    assert!(report
        .findings
        .iter()
        .any(|finding| finding.code == "guid_policy" && finding.message.contains("CreatorName")));

    let personal = temp.path().join("PersonalMod");
    let info = ModInfo::new("personal-vadim", "1.0.0", "Items", "Personal").with_creator("Vadim");
    write_mod(
        &personal,
        Some(&info.to_json_string().unwrap()),
        r#"<ModOps><ModOp GUID="191388" Type="addNextSibling"><Asset><Template>GuildhouseItem</Template><Values><Standard><GUID>2001000500</GUID><Name>x</Name></Standard></Values></Asset></ModOp></ModOps>"#,
    );
    let report = check_mod_path(&personal, Some(&registry));
    assert!(
        report.findings.iter().any(
            |finding| finding.code == "guid_policy" && finding.message.contains("personal-use")
        )
    );

    let broken = temp.path().join("BrokenMod");
    write_mod(
        &broken,
        Some(
            r#"{"Version":"1","ModID":"x","Category":{"English":"A"},"ModName":{"English":"B"},"FutureField":1}"#,
        ),
        "<ModOps></ModOps>",
    );
    let report = check_mod_path(&broken, None);
    assert!(report
        .findings
        .iter()
        .any(|finding| finding.code == "modinfo_invalid" && finding.message.contains("Version")));
    assert!(
        report
            .findings
            .iter()
            .any(|finding| finding.code == "modinfo_unknown_field"
                && finding.message.contains("FutureField"))
    );

    // No assets.xml at all.
    let empty = temp.path().join("EmptyMod");
    fs::create_dir_all(&empty).unwrap();
    let report = check_mod_path(&empty, None);
    assert!(report.findings.iter().any(|f| f.code == "assets_missing"));
}

#[test]
fn check_reports_2026_warnings_without_failing() {
    let Some(registry) = registry() else {
        eprintln!("SKIP: GUID range snapshot missing");
        return;
    };
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("WarnMod");
    let modinfo = r#"{
        "Anno": 7, "Version": "1.0.0", "ModID": "warn-mod-vadim",
        "Category": {"English": "Items"}, "ModName": {"English": "Warn Mod"},
        "CreatorName": "Vadim",
        "FutureField": 1,
        "Development": {"DeployPath": "${annoMods}/${modName}", "Future": true},
        "out": "${annoMods}/legacy",
        "DLCDependencies": [
            {"DLC": "Seatower", "Dependant": "partly"},
            {"DLC": "ThePassage", "Dependant": "maybe"}
        ]
    }"#;
    let assets = r#"<?xml version="1.0"?>
<ModOps>
  <ModOp GUID="191388" Type="addNextSibling">
    <Asset><Template>GuildhouseItem</Template><Values><Standard><GUID>2000100000</GUID><Name>good</Name></Standard></Values></Asset>
  </ModOp>
  <Include File="missing.include.xml" />
  <Include File="/../escape.xml" />
</ModOps>
"#;
    write_mod(&root, Some(modinfo), assets);
    fs::create_dir_all(root.join("data/Config")).unwrap();
    fs::create_dir_all(root.join("notes")).unwrap();
    fs::create_dir_all(root.join("data/config")).unwrap();
    fs::write(root.join("data/Config/UPPER file.txt"), b"x").unwrap();
    fs::write(root.join("notes/Upper Root.txt"), b"x").unwrap();
    fs::create_dir_all(root.join("tests")).unwrap();
    fs::write(root.join("tests/Ignored.xml"), b"<ModOps><ModOp").unwrap();
    fs::write(
        root.join("data/config/broken.xml"),
        b"<ModOps><ModOp GUID=\"1\"",
    )
    .unwrap();
    fs::write(
        root.join("data/config/comment.xml"),
        b"<!-- a -- b --><ModOps></ModOps>",
    )
    .unwrap();
    fs::write(
        root.join("data/config/fragment.include.xml"),
        br#"<ModOps><ModOp GUID="1" Path="/Values/X" /></ModOps>"#,
    )
    .unwrap();

    let report = check_mod_path(&root, Some(&registry));
    assert!(report.is_ok(), "{:?}", report.findings);
    assert_eq!(report.errors(), 0);
    assert!(!report.complete);
    assert!(
        report
            .skipped
            .iter()
            .any(|reason| reason.contains("patch-execution"))
    );
    let findings = |code: &str| -> Vec<&str> {
        report
            .findings
            .iter()
            .filter(|finding| finding.code == code)
            .map(|finding| finding.message.as_str())
            .collect()
    };
    assert!(
        findings("path_format")
            .iter()
            .any(|message| message.contains("UPPER file.txt")),
        "{:?}",
        report.findings
    );
    assert!(
        !findings("path_format")
            .iter()
            .any(|message| message.contains("Upper Root")),
        "root-level non-resource files are not path-checked"
    );
    assert!(
        findings("xml_syntax")
            .iter()
            .any(|message| message.contains("data/config/broken.xml"))
    );
    assert!(
        !findings("xml_syntax")
            .iter()
            .any(|message| message.contains("Ignored.xml")),
        "tests/ is ignored"
    );
    assert!(
        findings("xml_comment")
            .iter()
            .any(|message| message.contains("data/config/comment.xml")),
        "{:?}",
        report.findings
    );
    assert!(
        findings("modop_type")
            .iter()
            .any(|message| message.contains("fragment.include.xml"))
    );
    assert!(
        findings("include_file")
            .iter()
            .any(|message| message.contains("missing.include.xml"))
    );
    assert!(
        findings("include_path")
            .iter()
            .any(|message| message.contains("/../escape.xml")),
        "{:?}",
        report.findings
    );
    assert!(
        findings("modinfo_unknown_field")
            .iter()
            .any(|message| message.contains("FutureField"))
    );
    assert!(
        findings("modinfo_unknown_field")
            .iter()
            .any(|message| message.contains("Development.Future"))
    );
    assert!(
        !findings("modinfo_unknown_field")
            .iter()
            .any(|message| message.contains("\"out\""))
    );
    assert!(
        findings("modinfo_dlc_invalid")
            .iter()
            .any(|message| message.contains("Seatower"))
    );
    assert!(
        findings("modinfo_dlc_invalid")
            .iter()
            .any(|message| message.contains("maybe"))
    );
    assert!(
        findings("modinfo_invalid").is_empty(),
        "{:?}",
        report.findings
    );
    assert!(
        report
            .findings
            .iter()
            .all(|finding| finding.severity == CheckSeverity::Warning)
    );
}

#[test]
fn check_reads_modinfo_jsonc_with_comments() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("JsoncMod");
    let assets = root.join(ASSETS_XML_RELATIVE_PATH);
    fs::create_dir_all(assets.parent().unwrap()).unwrap();
    fs::write(&assets, "<ModOps></ModOps>").unwrap();
    let jsonc = r#"{
        // line comment with "quotes" and /* not a block start */
        "Version": "1.0.0", /* block comment with " and // inside */
        "ModID": "jsonc-mod-vadim",
        "Category": {"English": "Items // not a comment"},
        "ModName": {"English": "JSONC Mod /* kept */"},
        "Description": {"English": "says \"//\" and /* */ stays"}
    }"#;
    fs::write(root.join("modinfo.jsonc"), jsonc).unwrap();
    let report = check_mod_path(&root, None);
    let info = report.modinfo.as_ref().expect("modinfo.jsonc is read");
    assert_eq!(info.mod_id, "jsonc-mod-vadim");
    assert_eq!(info.category.english_text(), Some("Items // not a comment"));
    assert_eq!(info.mod_name.english_text(), Some("JSONC Mod /* kept */"));
    assert_eq!(
        info.description
            .as_ref()
            .and_then(|text| text.english_text()),
        Some("says \"//\" and /* */ stays")
    );
    assert_eq!(
        report
            .modinfo_path
            .as_ref()
            .and_then(|path| path.file_name())
            .map(|name| name.to_string_lossy().into_owned()),
        Some("modinfo.jsonc".to_string())
    );
    assert!(
        !report
            .findings
            .iter()
            .any(|finding| finding.code == "modinfo_missing" || finding.code == "modinfo_invalid"),
        "{:?}",
        report.findings
    );
    assert!(
        report
            .findings
            .iter()
            .all(|finding| finding.code != "modinfo_invalid")
    );

    // Direct file path to modinfo.jsonc works too.
    let direct = check_mod_path(&root.join("modinfo.jsonc"), None);
    assert_eq!(direct.root, root);
    assert!(direct.modinfo.is_some(), "{:?}", direct.findings);
    assert_eq!(
        direct.modinfo.as_ref().map(|info| info.mod_id.as_str()),
        Some("jsonc-mod-vadim")
    );

    // modinfo.jsonc is preferred over modinfo.json (case-insensitive).
    let both = temp.path().join("BothMod");
    let both_assets = both.join(ASSETS_XML_RELATIVE_PATH);
    fs::create_dir_all(both_assets.parent().unwrap()).unwrap();
    fs::write(&both_assets, "<ModOps></ModOps>").unwrap();
    fs::write(
        both.join("modinfo.json"),
        r#"{"Version":"1.0.0","ModID":"from-json","Category":{"English":"Items"},"ModName":{"English":"JSON"}}"#,
    )
    .unwrap();
    fs::write(
        both.join("modinfo.jsonc"),
        "// comment\n{\"Version\":\"1.0.0\",\"ModID\":\"from-jsonc\",\"Category\":{\"English\":\"Items\"},\"ModName\":{\"English\":\"JSONC\"}}",
    )
    .unwrap();
    let report = check_mod_path(&both, None);
    assert_eq!(
        report.modinfo.as_ref().map(|info| info.mod_id.as_str()),
        Some("from-jsonc")
    );
    assert!(report.modinfo_path.as_ref().is_some_and(|path| {
        path.file_name()
            .is_some_and(|name| name.eq_ignore_ascii_case("modinfo.jsonc"))
    }));

    // Upper-case file names are found case-insensitively.
    let upper = temp.path().join("UpperMod");
    let upper_assets = upper.join(ASSETS_XML_RELATIVE_PATH);
    fs::create_dir_all(upper_assets.parent().unwrap()).unwrap();
    fs::write(&upper_assets, "<ModOps></ModOps>").unwrap();
    fs::write(
        upper.join("MODINFO.JSON"),
        r#"{"Version":"1.0.0","ModID":"upper-mod","Category":{"English":"Items"},"ModName":{"English":"Upper"}}"#,
    )
    .unwrap();
    let report = check_mod_path(&upper, None);
    assert_eq!(
        report.modinfo.as_ref().map(|info| info.mod_id.as_str()),
        Some("upper-mod")
    );
    assert!(
        !report
            .findings
            .iter()
            .any(|finding| finding.code == "modinfo_missing")
    );
}

#[test]
fn check_handles_non_utf8_modinfo_as_warning() {
    let Some(registry) = registry() else {
        eprintln!("SKIP: GUID range snapshot missing");
        return;
    };
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("EncodingMod");
    write_mod(
        &root,
        None,
        r#"<?xml version="1.0"?><ModOps><ModOp GUID="191388" Type="addNextSibling"><Asset><Template>GuildhouseItem</Template><Values><Standard><GUID>2000100000</GUID><Name>x</Name></Standard></Values></Asset></ModOp></ModOps>"#,
    );
    fs::write(root.join("modinfo.json"), [0x7b, 0xff, 0xfe, 0x7d]).unwrap();
    let report = check_mod_path(&root, Some(&registry));
    assert!(report.is_ok(), "{:?}", report.findings);
    assert!(
        report
            .findings
            .iter()
            .any(|finding| finding.code == "modinfo_non_utf8"
                && finding.severity == CheckSeverity::Warning)
    );
    assert!(report.modinfo.is_none());
    assert!(!report.complete);
    assert!(
        report
            .skipped
            .iter()
            .any(|reason| reason.contains("non-UTF-8"))
    );
    assert!(
        !report
            .findings
            .iter()
            .any(|finding| finding.code == "guid_policy")
    );

    // Personal-use GUID definitions are still errors when metadata is skipped.
    fs::write(
        root.join(ASSETS_XML_RELATIVE_PATH),
        r#"<ModOps><ModOp GUID="191388" Type="addNextSibling"><Asset><Template>GuildhouseItem</Template><Values><Standard><GUID>2001000500</GUID><Name>x</Name></Standard></Values></Asset></ModOp></ModOps>"#,
    )
    .unwrap();
    let report = check_mod_path(&root, Some(&registry));
    assert!(!report.is_ok());
    assert!(
        report.findings.iter().any(
            |finding| finding.code == "guid_policy" && finding.message.contains("personal-use")
        )
    );
}

#[test]
fn check_guid_declarations_and_creator_rules() {
    let Some(registry) = registry() else {
        eprintln!("SKIP: GUID range snapshot missing");
        return;
    };
    let temp = tempfile::tempdir().unwrap();

    // Unknown reservation + unknown owner range are declaration errors and
    // are not duplicated as per-GUID UnregisteredReservation findings.
    let unknown = temp.path().join("UnknownRanges");
    let info = ModInfo::new("unknown-ranges-vadim", "1.0.0", "Items", "Unknown Ranges")
        .with_creator("Vadim")
        .with_guid_ranges(vec![
            GuidRangeDeclaration::Name("Unknown Person".into()),
            GuidRangeDeclaration::Range {
                start: 1_500_000_000,
                end: 1_500_000_000,
                owner: "Collaborator".into(),
            },
        ]);
    write_mod(
        &unknown,
        Some(&info.to_json_string().unwrap()),
        r#"<ModOps><ModOp GUID="191388" Type="addNextSibling"><Asset><Template>GuildhouseItem</Template><Values><Standard><GUID>1500000000</GUID><Name>x</Name></Standard></Values></Asset></ModOp></ModOps>"#,
    );
    let report = check_mod_path(&unknown, Some(&registry));
    assert!(!report.is_ok());
    let declarations: Vec<_> = report
        .findings
        .iter()
        .filter(|finding| finding.code == "guid_declaration")
        .collect();
    assert_eq!(declarations.len(), 2, "{:?}", report.findings);
    assert!(
        declarations
            .iter()
            .all(|finding| finding.severity == CheckSeverity::Error)
    );
    assert!(
        declarations
            .iter()
            .any(|finding| finding.message.contains("Unknown Person"))
    );
    assert!(
        declarations
            .iter()
            .any(|finding| finding.message.contains("Collaborator"))
    );
    assert!(
        !report
            .findings
            .iter()
            .any(|finding| finding.code == "guid_policy"),
        "{:?}",
        report.findings
    );

    // Valid declarations authorize registered ranges of other creators.
    let authorized = temp.path().join("AuthorizedRanges");
    let info = ModInfo::new(
        "authorized-ranges-vadim",
        "1.0.0",
        "Items",
        "Authorized Ranges",
    )
    .with_creator("Vadim")
    .with_guid_ranges(vec![
        GuidRangeDeclaration::Name("Pawel Malecki".into()),
        GuidRangeDeclaration::Range {
            start: 1_500_000_000,
            end: 1_500_000_005,
            owner: "Serp's Mods".into(),
        },
    ]);
    write_mod(
        &authorized,
        Some(&info.to_json_string().unwrap()),
        r#"<ModOps><ModOp GUID="191388" Type="addNextSibling"><Asset><Template>GuildhouseItem</Template><Values><Standard><GUID>1400000000</GUID><Name>a</Name></Standard></Values></Asset></ModOp><ModOp GUID="191388" Type="addNextSibling"><Asset><Template>GuildhouseItem</Template><Values><Standard><GUID>1500000000</GUID><Name>b</Name></Standard></Values></Asset></ModOp></ModOps>"#,
    );
    let report = check_mod_path(&authorized, Some(&registry));
    assert!(report.is_ok(), "{:?}", report.findings);

    // CreatorName is only required when the mod adds asset definitions
    // (GUID + Template/BaseAssetGUID).
    let no_creator = temp.path().join("NoCreatorNoDefinitions");
    let info = ModInfo::new("no-creator-vadim", "1.0.0", "Items", "No Creator");
    write_mod(
        &no_creator,
        Some(&info.to_json_string().unwrap()),
        r#"<ModOps><ModOp GUID="191388" Type="replace" Path="/"><Asset><Values><Standard><GUID>2000100000</GUID><Name>x</Name></Standard></Values></Asset></ModOp></ModOps>"#,
    );
    let report = check_mod_path(&no_creator, Some(&registry));
    assert!(report.is_ok(), "{:?}", report.findings);
    assert!(
        !report
            .findings
            .iter()
            .any(|finding| finding.message.contains("CreatorName"))
    );

    // The legacy shared-pools mod intentionally has no single CreatorName.
    let shared = temp.path().join("SharedPools");
    let info = ModInfo::new(
        "shared-pools-and-definitions",
        "1.0.0",
        "Items",
        "Shared Pools",
    );
    write_mod(
        &shared,
        Some(&info.to_json_string().unwrap()),
        r#"<ModOps><ModOp GUID="191388" Type="addNextSibling"><Asset><Template>GuildhouseItem</Template><Values><Standard><GUID>2000100000</GUID><Name>x</Name></Standard></Values></Asset></ModOp></ModOps>"#,
    );
    let report = check_mod_path(&shared, Some(&registry));
    assert!(report.is_ok(), "{:?}", report.findings);

    // Any other mod adding assets without CreatorName fails.
    let missing = temp.path().join("MissingCreator");
    let info = ModInfo::new("missing-creator-vadim", "1.0.0", "Items", "Missing Creator");
    write_mod(
        &missing,
        Some(&info.to_json_string().unwrap()),
        r#"<ModOps><ModOp GUID="191388" Type="addNextSibling"><Asset><Template>GuildhouseItem</Template><Values><Standard><GUID>2000100000</GUID><Name>x</Name></Standard></Values></Asset></ModOp></ModOps>"#,
    );
    let report = check_mod_path(&missing, Some(&registry));
    assert!(!report.is_ok());
    assert!(
        report
            .findings
            .iter()
            .any(|finding| finding.code == "guid_policy"
                && finding.message.contains("CreatorName"))
    );

    // Special-purpose reservations are not ownership errors.
    let special = temp.path().join("SpecialRange");
    let info = ModInfo::new("special-range-vadim", "1.0.0", "Items", "Special Range")
        .with_creator("Vadim");
    write_mod(
        &special,
        Some(&info.to_json_string().unwrap()),
        r#"<ModOps><ModOp GUID="191388" Type="addNextSibling"><Asset><Template>GuildhouseItem</Template><Values><Standard><GUID>2147480000</GUID><Name>x</Name></Standard></Values></Asset></ModOp></ModOps>"#,
    );
    let report = check_mod_path(&special, Some(&registry));
    assert!(report.is_ok(), "{:?}", report.findings);

    // Invalid GuidRanges syntax is an error (parse failure -> modinfo_invalid).
    let syntax = temp.path().join("RangeSyntax");
    let broken_modinfo = r#"{"Anno":7,"Version":"1.0.0","ModID":"range-syntax-vadim","Category":{"English":"Items"},"ModName":{"English":"Range Syntax"},"GuidRanges":[{"200-100":"Collaborator"}]}"#;
    write_mod(&syntax, Some(broken_modinfo), r#"<ModOps></ModOps>"#);
    let report = check_mod_path(&syntax, Some(&registry));
    assert!(!report.is_ok());
    assert!(
        report
            .findings
            .iter()
            .any(|finding| finding.code == "modinfo_invalid"
                && finding.message.contains("GuidRanges"))
    );
}

#[test]
fn check_snapshot_mode_bundled_guid_ranges() {
    let bundled = GuidRangeRegistry::bundled_1800();
    let Some(registry) = registry() else {
        eprintln!("SKIP: GUID range snapshot missing");
        return;
    };
    let temp = tempfile::tempdir().unwrap();

    let unregistered = 1_337_480_000u32;
    assert!(bundled.lookup(unregistered).is_none());
    let ok_mod = temp.path().join("SnapshotOk");
    let info =
        ModInfo::new("snapshot-ok-vadim", "1.0.0", "Items", "Snapshot Ok").with_creator("Vadim");
    let assets = format!(
        r#"<ModOps><ModOp GUID="191388" Type="addNextSibling"><Asset><Template>GuildhouseItem</Template><Values><Standard><GUID>{unregistered}</GUID><Name>x</Name></Standard></Values></Asset></ModOp></ModOps>"#
    );
    write_mod(&ok_mod, Some(&info.to_json_string().unwrap()), &assets);
    let report = check_mod_path(&ok_mod, Some(&bundled));
    assert!(report.is_ok(), "{:?}", report.findings);
    assert!(!report.complete);
    assert!(
        report
            .skipped
            .iter()
            .any(|reason| reason.contains("guid-snapshot"))
    );
    // The live registry rejects the same unregistered GUID.
    let report = check_mod_path(&ok_mod, Some(&registry));
    assert!(!report.is_ok());
    assert!(
        report.findings.iter().any(
            |finding| finding.code == "guid_policy" && finding.message.contains("unregistered")
        )
    );

    // Known reservations are still checked in snapshot mode.
    let known = temp.path().join("SnapshotKnown");
    let info = ModInfo::new("snapshot-known-vadim", "1.0.0", "Items", "Snapshot Known")
        .with_creator("Vadim");
    write_mod(
        &known,
        Some(&info.to_json_string().unwrap()),
        r#"<ModOps><ModOp GUID="191388" Type="addNextSibling"><Asset><Template>GuildhouseItem</Template><Values><Standard><GUID>1400000000</GUID><Name>x</Name></Standard></Values></Asset></ModOp></ModOps>"#,
    );
    let report = check_mod_path(&known, Some(&bundled));
    assert!(!report.is_ok());
    assert!(
        report
            .findings
            .iter()
            .any(|finding| finding.code == "guid_policy"
                && finding.message.contains("Pawel Malecki"))
    );

    // Unknown reservation names are skipped in snapshot mode; explicit ranges
    // conflicting with known reservations are errors.
    let declared = temp.path().join("SnapshotDeclared");
    let info = ModInfo::new(
        "snapshot-declared-vadim",
        "1.0.0",
        "Items",
        "Snapshot Declared",
    )
    .with_creator("Vadim")
    .with_guid_ranges(vec![GuidRangeDeclaration::Name("Future Creator".into())]);
    write_mod(
        &declared,
        Some(&info.to_json_string().unwrap()),
        r#"<ModOps><ModOp GUID="191388" Type="addNextSibling"><Asset><Template>GuildhouseItem</Template><Values><Standard><GUID>2000100000</GUID><Name>x</Name></Standard></Values></Asset></ModOp></ModOps>"#,
    );
    let report = check_mod_path(&declared, Some(&bundled));
    assert!(report.is_ok(), "{:?}", report.findings);

    let conflict = temp.path().join("SnapshotConflict");
    let info = ModInfo::new(
        "snapshot-conflict-vadim",
        "1.0.0",
        "Items",
        "Snapshot Conflict",
    )
    .with_creator("Vadim")
    .with_guid_ranges(vec![GuidRangeDeclaration::Range {
        start: 1_400_000_000,
        end: 1_400_000_010,
        owner: "Collaborator".into(),
    }]);
    write_mod(
        &conflict,
        Some(&info.to_json_string().unwrap()),
        r#"<ModOps><ModOp GUID="191388" Type="addNextSibling"><Asset><Template>GuildhouseItem</Template><Values><Standard><GUID>2000100000</GUID><Name>x</Name></Standard></Values></Asset></ModOp></ModOps>"#,
    );
    let report = check_mod_path(&conflict, Some(&bundled));
    assert!(!report.is_ok());
    assert!(
        report
            .findings
            .iter()
            .any(|finding| finding.code == "guid_declaration"
                && finding.message.contains("Pawel Malecki"))
    );
}

#[test]
fn check_modops_malformed_xml_and_invalid_modop_are_warnings() {
    let Some(registry) = registry() else {
        eprintln!("SKIP: GUID range snapshot missing");
        return;
    };
    let temp = tempfile::tempdir().unwrap();
    let info =
        ModInfo::new("modop-warn-vadim", "1.0.0", "Items", "ModOp Warn").with_creator("Vadim");
    let json = info.to_json_string().unwrap();

    // Missing Type is a warning (2026 "invalid ModOp -> Warning").
    let missing_type = temp.path().join("MissingType");
    write_mod(
        &missing_type,
        Some(&json),
        r#"<ModOps><ModOp GUID="191388" Path="/Values/X" /><ModOp GUID="191388" Type="addNextSibling"><Asset><Template>GuildhouseItem</Template><Values><Standard><GUID>2000100000</GUID><Name>x</Name></Standard></Values></Asset></ModOp></ModOps>"#,
    );
    let report = check_mod_path(&missing_type, Some(&registry));
    assert!(report.is_ok(), "{:?}", report.findings);
    assert!(report.findings.iter().any(
        |finding| finding.code == "missing_type" && finding.severity == CheckSeverity::Warning
    ));
    assert!(
        !report
            .findings
            .iter()
            .any(|finding| finding.code == "modops_invalid")
    );

    // Malformed assets.xml is a warning, not an error.
    let malformed = temp.path().join("MalformedXml");
    write_mod(
        &malformed,
        Some(&json),
        r#"<ModOps><ModOp GUID="191388" Type="addNextSibling"><Asset><Template>GuildhouseItem</Template><Values><Standard><GUID>2000100000</GUID><Name>x</Name></Standard></Values></Asset></ModOp>"#,
    );
    let report = check_mod_path(&malformed, Some(&registry));
    assert!(report.is_ok(), "{:?}", report.findings);
    assert!(
        report
            .findings
            .iter()
            .any(|finding| finding.code == "xml_syntax"
                && finding.severity == CheckSeverity::Warning),
        "{:?}",
        report.findings
    );
    assert!(!report.complete);
    assert!(report.skipped.iter().any(|reason| reason.contains("xml")));
}

#[test]
fn check_reports_unknown_language_as_warning() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("UnknownLangMod");
    let modinfo = r#"{"Anno":7,"Version":"1.0.0","ModID":"unknown-lang-vadim","Category":{"English":"Items"},"ModName":{"English":"Unknown Lang","Klingon":"Qapla'"}}"#;
    write_mod(&root, Some(modinfo), "<ModOps></ModOps>");
    let report = check_mod_path(&root, None);
    assert!(report.is_ok(), "{:?}", report.findings);
    let unknown: Vec<_> = report
        .findings
        .iter()
        .filter(|finding| {
            finding.code == "modinfo_unknown_field" && finding.severity == CheckSeverity::Warning
        })
        .collect();
    assert_eq!(unknown.len(), 1, "{:?}", report.findings);
    assert!(
        unknown[0].message.contains("Klingon") && unknown[0].message.contains("ModName"),
        "{}",
        unknown[0].message
    );
    assert!(
        !report
            .findings
            .iter()
            .any(|finding| finding.code == "modinfo_invalid"),
        "{:?}",
        report.findings
    );

    // Strict ModInfo::validate still rejects the unknown language key.
    let info = ModInfo::from_json_str(modinfo).unwrap();
    assert_eq!(
        info.validate(),
        Err(modtool_mods::ModInfoError::UnknownLanguage {
            field: "ModName",
            key: "Klingon".into(),
        })
    );
}

#[test]
fn check_reports_unknown_language_and_a_second_fault() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("UnknownLangAndEmptyLoadAfter");
    let modinfo = r#"{"Anno":7,"Version":"1.0.0","ModID":"unknown-lang-second","Category":{"English":"Items"},"ModName":{"English":"Unknown Lang","Klingon":"Qapla'"},"LoadAfterIds":[""]}"#;
    write_mod(&root, Some(modinfo), "<ModOps></ModOps>");
    let report = check_mod_path(&root, None);
    assert!(!report.is_ok(), "{:?}", report.findings);
    assert!(
        report.findings.iter().any(|finding| {
            finding.code == "modinfo_unknown_field"
                && finding.severity == CheckSeverity::Warning
                && finding.message.contains("Klingon")
                && finding.message.contains("ModName")
        }),
        "{:?}",
        report.findings
    );
    assert!(
        report.findings.iter().any(|finding| {
            finding.code == "modinfo_invalid"
                && finding.severity == CheckSeverity::Error
                && finding.message.contains("LoadAfterIds")
        }),
        "{:?}",
        report.findings
    );
}

#[test]
fn old_type_spellings_pass_the_1800_lint() {
    let document = ModOpsDocument::parse(
        r#"<ModOps>
  <ModOp GUID="1" Type="Replace" Path="/"><Asset><Template>T</Template><Values><Standard><GUID>1</GUID></Standard></Values></Asset></ModOp>
  <ModOp GUID="2" Type="Add" Path="/Values"/>
  <ModOp GUID="3" Type="Remove" Path="/Values"/>
  <ModOp GUID="4" Type="AddNextSibling"/>
  <ModOp GUID="5" Type="addnextsibling"/>
  <ModOp GUID="6" Type="addnextSibling"/>
  <ModOp GUID="7" Type="AddPrevSibling"/>
  <ModOp GUID="8" Type="addprevsibling" Path="/Values"/>
  <ModOp GUID="9" Type="Merge" Path="/Values"/>
</ModOps>"#,
    )
    .expect("parses");
    let findings = check_anno_1800(&document);
    assert!(
        !findings
            .iter()
            .any(|finding| finding.code == "unknown_type"),
        "{findings:?}"
    );
    assert!(
        findings
            .iter()
            .all(|finding| finding.code != "missing_path"),
        "{findings:?}"
    );
}
