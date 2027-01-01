//! Updated Anno Mod Loader metadata (`modinfo.json`) and GUID range registry
//! (`anno-mods/GuidRanges`) tests.
//!
//! References:
//! * <https://jakobharder.github.io/anno-mod-loader/modinfo/>
//! * <https://jakobharder.github.io/anno-mod-loader/loading-order/>
//! * <https://jakobharder.github.io/anno-mod-loader/annomod/#check-mods>
//! * <https://github.com/anno-mods/GuidRanges>

use std::fs;
use std::path::PathBuf;

use modtool_mods::{
    ANNO_1800, ANNO_1800_DLC_IDS, ASSETS_XML_RELATIVE_PATH, BUNDLED_1800_GUID_RANGES,
    CompileOptions, DEFAULT_DEVELOPMENT_DEPLOY_PATH, DEVELOPMENT_FIELDS, DLC_DEPENDENCY_FIELDS,
    Development, DlcDependant, DlcDependency, GuidDeclarationIssue, GuidIssue,
    GuidRangeDeclaration, GuidRangeRegistry, GuidRegistryMode, InstallRequest,
    KNOWN_TOP_LEVEL_FIELDS, LATE_PHASE_LOAD_AFTER, LocalizedText, ModFileKind, ModInfo,
    ModInfoError, ModMetadata, ModStore, PERSONAL_GUID_RANGE, SAFE_GUID_RANGE, WriteOptions,
    check_new_asset_guids, compile_to_mod_folder_with, creator_key, is_anno_1800_dlc,
    validate_guid_range_declarations,
};
use serde_json::json;

fn registry_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../_research/guid-ranges/1800-guids.md")
}

fn registry() -> Option<GuidRangeRegistry> {
    let path = registry_path();
    if !path.is_file() {
        eprintln!("SKIP: GUID range snapshot missing at {}", path.display());
        return None;
    }
    Some(GuidRangeRegistry::load_markdown(&path, ANNO_1800).expect("registry parses"))
}

#[test]
fn modinfo_serializes_like_the_documented_anno_1800_format() {
    let info = ModInfo::new("my-mod-vadim", "1.2.3", "Gameplay", "My Mod")
        .with_description_english("Adds a thing.")
        .with_category_translation("German", "Spielmechanik")
        .with_mod_name_translation("German", "Meine Mod")
        .with_creator("Vadim")
        .with_creator_contact("https://example.invalid/my-mod")
        .with_mod_dependencies(["other-mod"])
        .with_load_after_ids([LATE_PHASE_LOAD_AFTER, "post-a"])
        .with_deprecate_ids(["old-mod"])
        .with_incompatible_ids(["bad-mod"])
        .with_dlc_dependency("ThePassage", DlcDependant::Partly)
        .with_dlc_dependency("SeatOfPower", DlcDependant::Required)
        .with_dlc_dependency("Docklands", DlcDependant::AtLeastOneRequired)
        .with_known_issue_english("Birds.")
        .with_modio_resource_id(12345)
        .with_guid_ranges(vec![
            GuidRangeDeclaration::Name("Vadim".to_owned()),
            GuidRangeDeclaration::Range {
                start: 1_500_000_000,
                end: 1_500_000_000,
                owner: "Collaborator".to_owned(),
            },
            GuidRangeDeclaration::Range {
                start: 1_500_000_100,
                end: 1_500_000_199,
                owner: "Collaborator".to_owned(),
            },
        ]);
    info.validate().expect("valid modinfo");
    assert!(info.is_late_phase());

    let json = info.to_json_string().expect("json");
    assert!(json.ends_with("}\n"));
    let value: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(value["Anno"], 7);
    assert_eq!(value["Version"], "1.2.3");
    assert_eq!(value["ModID"], "my-mod-vadim");
    assert_eq!(value["Category"]["English"], "Gameplay");
    assert_eq!(value["Category"]["German"], "Spielmechanik");
    assert_eq!(value["ModName"]["English"], "My Mod");
    assert_eq!(value["Description"]["English"], "Adds a thing.");
    assert_eq!(value["CreatorName"], "Vadim");
    assert_eq!(value["CreatorContact"], "https://example.invalid/my-mod");
    assert_eq!(value["ModDependencies"], serde_json::json!(["other-mod"]));
    assert_eq!(value["LoadAfterIds"], serde_json::json!(["*", "post-a"]));
    assert_eq!(value["DeprecateIds"], serde_json::json!(["old-mod"]));
    assert_eq!(value["IncompatibleIds"], serde_json::json!(["bad-mod"]));
    assert_eq!(
        value["DLCDependencies"],
        serde_json::json!([
            { "DLC": "ThePassage", "Dependant": "partly" },
            { "DLC": "SeatOfPower", "Dependant": "required" },
            { "DLC": "Docklands", "Dependant": "atLeastOneRequired" }
        ])
    );
    assert_eq!(
        value["KnownIssues"],
        serde_json::json!([{ "English": "Birds." }])
    );
    assert_eq!(value["ModioResourceId"], 12345);
    assert_eq!(
        value["GuidRanges"],
        serde_json::json!([
            "Vadim",
            { "1500000000": "Collaborator" },
            { "1500000100-1500000199": "Collaborator" }
        ])
    );

    let parsed = ModInfo::from_json_str(&json).expect("round-trip parse");
    assert_eq!(parsed, info);
    assert!(ModInfo::unknown_top_level_fields(&json).unwrap().is_empty());
}

#[test]
fn minimal_modinfo_omits_optional_fields_and_defaults_anno_7() {
    let info = ModInfo::new("first-mod-jakob", "1.0.0", "Gameplay", "First Mod");
    info.validate().unwrap();
    let json = info.to_json_string().unwrap();
    let value: serde_json::Value = serde_json::from_str(&json).unwrap();
    let object = value.as_object().unwrap();
    assert_eq!(object.len(), 5, "{json}");
    assert_eq!(value["Anno"], 7);
    assert!(!json.contains("Description"));
    assert!(!json.contains("LoadAfterIds"));
    assert!(!info.is_late_phase());
}

#[test]
fn validation_reports_the_documented_rules() {
    // Mandatory fields / version format.
    let mut info = ModInfo::new("id-creator", "1.0.0", "Gameplay", "Name");
    info.mod_id = "  ".into();
    assert_eq!(info.validate(), Err(ModInfoError::EmptyModId));
    for bad in ["1", "1.0.0.0", "v1.0", "1.0.x", "", "1..0"] {
        let info = ModInfo::new("id-creator", bad, "Gameplay", "Name");
        assert_eq!(
            info.validate(),
            Err(ModInfoError::InvalidVersion(bad.to_owned())),
            "version {bad:?}"
        );
    }
    for good in ["1.0263", "1.0", "0.0.1", "1.0.0", "12.34.56"] {
        ModInfo::new("id-creator", good, "Gameplay", "Name")
            .validate()
            .unwrap();
    }
    let mut info = ModInfo::new("id-creator", "1.0.0", "Gameplay", "Name");
    info.category = LocalizedText::default();
    assert_eq!(
        info.validate(),
        Err(ModInfoError::MissingEnglish { field: "Category" })
    );
    let mut info = ModInfo::new("id-creator", "1.0.0", "Gameplay", "Name");
    info.mod_name = LocalizedText::default().with("German", "Nur Deutsch");
    assert_eq!(
        info.validate(),
        Err(ModInfoError::MissingEnglish { field: "ModName" })
    );
    let mut info = ModInfo::new("id-creator", "1.0.0", "Gameplay", "Name");
    info.mod_name = LocalizedText::english("Name").with("Klingon", "Qapla'");
    assert_eq!(
        info.validate(),
        Err(ModInfoError::UnknownLanguage {
            field: "ModName",
            key: "Klingon".into(),
        })
    );
    // 1800 uses Chinese (Simplified) and Taiwanese (Traditional); the
    // Anno 117-only language keys are rejected for 1800.
    let mut info = ModInfo::new("id-creator", "1.0.0", "Gameplay", "Name");
    info.mod_name = LocalizedText::english("Name")
        .with("Chinese", "名称")
        .with("Taiwanese", "名稱");
    info.validate().expect("1800 language keys");
    for key in ["ChineseSimplified", "ChineseTraditional", "Brazilian"] {
        let mut info = ModInfo::new("id-creator", "1.0.0", "Gameplay", "Name");
        info.mod_name = LocalizedText::english("Name").with(key, "x");
        assert_eq!(
            info.validate(),
            Err(ModInfoError::UnknownLanguage {
                field: "ModName",
                key: key.into(),
            }),
            "{key} is Anno 117-only"
        );
    }
    // Anno 8 is Anno 117; this generator validates Anno 1800 metadata.
    let info = ModInfo::new("id-creator", "1.0.0", "Gameplay", "Name").with_anno(8);
    assert_eq!(info.validate(), Err(ModInfoError::UnsupportedAnno(8)));
    // Empty dependency entries and DLC rules.
    let info = ModInfo::new("id-creator", "1.0.0", "Gameplay", "Name").with_load_after_ids([""]);
    assert!(matches!(
        info.validate(),
        Err(ModInfoError::EmptyEntry { .. })
    ));
    let info = ModInfo::new("id-creator", "1.0.0", "Gameplay", "Name")
        .with_dlc_dependency("ThePassage", DlcDependant::Partly)
        .with_dlc_dependency("ThePassage", DlcDependant::Required);
    assert_eq!(
        info.validate(),
        Err(ModInfoError::DuplicateDlc("ThePassage".into()))
    );
    let info = ModInfo::new("id-creator", "1.0.0", "Gameplay", "Name")
        .with_dlc_dependency(" ", DlcDependant::Required);
    assert_eq!(info.validate(), Err(ModInfoError::EmptyDlc));
    // Invalid GuidRanges JSON (multi-key object, wrong order, non-numeric).
    assert!(ModInfo::from_json_str(
        r#"{"Version":"1.0.0","ModID":"x","Category":{"English":"A"},"ModName":{"English":"B"},"GuidRanges":[{"1":"A","2":"B"}]}"#
    )
    .is_err());
    assert!(ModInfo::from_json_str(
        r#"{"Version":"1.0.0","ModID":"x","Category":{"English":"A"},"ModName":{"English":"B"},"GuidRanges":[{"200-100":"A"}]}"#
    )
    .is_err());
    assert!(ModInfo::from_json_str(
        r#"{"Version":"1.0.0","ModID":"x","Category":{"English":"A"},"ModName":{"English":"B"},"GuidRanges":[{"abc":"A"}]}"#
    )
    .is_err());
    // Unknown top-level keys are warnings, not parse errors.
    let json = r#"{"Version":"1.0.0","ModID":"x","Category":{"English":"A"},"ModName":{"English":"B"},"FutureField":1}"#;
    assert_eq!(
        ModInfo::unknown_top_level_fields(json).unwrap(),
        vec!["FutureField".to_string()]
    );
    assert!(ModInfo::from_json_str(json).is_ok());
}

#[test]
fn version_accepts_two_or_three_numeric_parts() {
    for good in ["1.0263", "1.0", "0.0.1", "1.0.0", "12.34.56"] {
        ModInfo::new("id-creator", good, "Gameplay", "Name")
            .validate()
            .unwrap_or_else(|error| panic!("version {good:?} must be valid: {error}"));
    }
    for bad in ["1", "1.0.0.0", "v1.0", "1.0.x", "", "1..0"] {
        let info = ModInfo::new("id-creator", bad, "Gameplay", "Name");
        assert_eq!(
            info.validate(),
            Err(ModInfoError::InvalidVersion(bad.to_owned())),
            "version {bad:?}"
        );
    }
    let message = ModInfoError::InvalidVersion("1".into()).to_string();
    assert!(
        message.contains("three numbers")
            && message.contains("MAJOR.Minor.patch")
            && message.contains("two numbers are accepted"),
        "{message}"
    );
}

#[test]
fn real_modinfo_null_localized_entries_parse_and_validate() {
    // Shape of a real installed 1800 modinfo: 2-part version, null localized
    // entries, KnownIssues with a null English value, unknown top-level key.
    let json = r#"{
        "Version": "1.0263",
        "ModID": "Community_Patch",
        "IncompatibleIds": null,
        "ModDependencies": null,
        "LoadAfterIds": ["*", "1_TextBugfixes"],
        "DeprecateIds": ["old-mod"],
        "Category": {"English": "Fix", "German": null},
        "ModName": {"English": "Community Bugfixes", "French": null},
        "Description": {"English": "Fixes things.", "Chinese": null},
        "KnownIssues": [{"English": null}],
        "CreatorName": null,
        "changelog": "Fixes listed in the forum thread."
    }"#;
    let info = ModInfo::from_json_str(json).expect("null localized entries must parse");
    info.validate()
        .expect("real modinfo with null localized entries must validate");
    assert_eq!(info.category.english_text(), Some("Fix"));
    assert_eq!(info.category.get("German"), None);
    assert_eq!(info.mod_name.english_text(), Some("Community Bugfixes"));
    assert_eq!(info.mod_name.get("French"), None);
    assert_eq!(
        info.description
            .as_ref()
            .and_then(LocalizedText::english_text),
        Some("Fixes things.")
    );
    assert_eq!(info.known_issues.len(), 1);
    assert!(info.known_issues[0].0.contains_key("English"));
    assert_eq!(info.known_issues[0].english_text(), None);
    assert_eq!(info.known_issues[0].get("English"), None);
    assert_eq!(
        ModInfo::unknown_top_level_fields(json).unwrap(),
        vec!["changelog".to_string()]
    );

    // English key with a null value is allowed for Category, ModName and
    // Description; other languages and KnownIssues have no required/empty
    // checks, and unknown top-level keys stay warnings (not parse errors).
    let null_english = r#"{
        "Version": "1.0.0",
        "ModID": "null-english",
        "Category": {"English": null, "German": ""},
        "ModName": {"English": null},
        "Description": {"English": null},
        "KnownIssues": [{"English": null}, {"German": ""}, {}],
        "changelog": {"anything": true}
    }"#;
    let parsed = ModInfo::from_json_str(null_english).expect("null English values parse");
    parsed
        .validate()
        .expect("English key present with null is allowed");
    assert_eq!(parsed.category.english_text(), None);
    assert_eq!(parsed.mod_name.english_text(), None);
    assert_eq!(
        parsed
            .description
            .as_ref()
            .and_then(LocalizedText::english_text),
        None
    );
    assert_eq!(
        ModInfo::unknown_top_level_fields(null_english).unwrap(),
        vec!["changelog".to_string()]
    );
    let serialized = parsed.to_json_string().unwrap();
    let value: serde_json::Value = serde_json::from_str(&serialized).unwrap();
    assert_eq!(value["Category"]["English"], serde_json::Value::Null);
    assert_eq!(value["Category"]["German"], "");
    assert_eq!(
        value["KnownIssues"],
        json!([{"English": null}, {"German": ""}, {}])
    );

    // The English key itself is still required for the three required
    // localized fields.
    for field in ["Category", "ModName", "Description"] {
        let missing = match field {
            "Category" => {
                r#"{"Version":"1.0.0","ModID":"missing","Category":{"German":"x"},"ModName":{"English":"N"}}"#
            }
            "ModName" => {
                r#"{"Version":"1.0.0","ModID":"missing","Category":{"English":"A"},"ModName":{"German":"x"}}"#
            }
            _ => {
                r#"{"Version":"1.0.0","ModID":"missing","Category":{"English":"A"},"ModName":{"English":"N"},"Description":{"German":"x"}}"#
            }
        };
        let parsed = ModInfo::from_json_str(missing).unwrap();
        assert_eq!(
            parsed.validate(),
            Err(ModInfoError::MissingEnglish { field }),
            "{field}"
        );
    }

    // Legacy shipped shape: null entries and KnownIssues: null parse; the
    // 1-part version is rejected by validate (covered by the version test).
    let legacy_json = r#"{
        "Version": "1",
        "ModID": "Spice_LanguageFilter",
        "ModDependencies": null,
        "Category": {"Chinese": null, "English": "Adjustments", "German": "Anpassung"},
        "ModName": {"English": "Bad Language Filter removed", "Polish": null},
        "KnownIssues": null
    }"#;
    let legacy =
        ModInfo::from_json_str(legacy_json).expect("legacy modinfo with null entries parses");
    assert_eq!(legacy.category.english_text(), Some("Adjustments"));
    assert_eq!(legacy.category.get("Chinese"), None);
    assert_eq!(
        legacy.mod_name.english_text(),
        Some("Bad Language Filter removed")
    );
    assert!(legacy.known_issues.is_empty());

    let null_entry = LocalizedText::english("A").with_null("German");
    assert_eq!(null_entry.get("German"), None);
    assert!(null_entry.0.contains_key("German"));
}

#[test]
fn shipped_guid_range_registry_parses_and_allocates() {
    let Some(registry) = registry() else { return };
    assert_eq!(
        registry.safe().start,
        *SAFE_GUID_RANGE.start(),
        "safe range start"
    );
    assert_eq!(
        registry.safe().end,
        *SAFE_GUID_RANGE.end(),
        "safe range end"
    );
    assert_eq!(registry.personal().start, *PERSONAL_GUID_RANGE.start());
    assert_eq!(registry.personal().end, *PERSONAL_GUID_RANGE.end());
    assert!(
        registry.ranges.len() > 100,
        "{} ranges",
        registry.ranges.len()
    );

    // The user's registered creator range (registry entry "Vadim").
    let vadim = registry.ranges_for_owner("Vadim");
    assert_eq!(vadim.len(), 1);
    assert_eq!(
        (vadim[0].start, vadim[0].end),
        (2_000_100_000, 2_000_100_999)
    );
    assert_eq!(registry.allocate("vadim", &[]), Some(2_000_100_000));
    assert_eq!(
        registry.allocate("Vadim", &[2_000_100_000, 2_000_100_001]),
        Some(2_000_100_002)
    );
    let full: Vec<u32> = (2_000_100_000..=2_000_100_999).collect();
    assert_eq!(registry.allocate("Vadim", &full), None);
    assert_eq!(registry.allocate("Nobody", &[]), None);
    // Personal use is a registry row too.
    assert_eq!(registry.allocate("Personal use", &[]), Some(2_001_000_000));
    assert!(registry.is_personal_guid(2_001_000_500));
    assert!(!registry.is_personal_guid(2_000_100_000));

    // Legacy ModTool 5.5 allocates from 1,400,000,000, which belongs to
    // another registered creator (Pawel Malecki).
    let legacy = registry.lookup(1_400_000_000).expect("1.4e9 is registered");
    assert_eq!(legacy.owner, "Pawel Malecki");
    assert_eq!((legacy.start, legacy.end), (1_400_000_000, 1_400_099_999));
    let pawel = registry.allocate("Pawel Malecki", &[]);
    assert_eq!(pawel, Some(1_400_000_000));
}

#[test]
fn publication_checks_follow_annomod_rules() {
    let Some(registry) = registry() else { return };
    // Personal-use range always fails.
    let issues = check_new_asset_guids(&[2_001_000_500], Some("Vadim"), &[], Some(&registry));
    assert_eq!(
        issues,
        vec![GuidIssue::PersonalUse {
            guid: 2_001_000_500
        }]
    );
    // Outside the official safe range.
    let issues = check_new_asset_guids(&[500], Some("Vadim"), &[], Some(&registry));
    assert_eq!(issues, vec![GuidIssue::OutsideSafeRange { guid: 500 }]);

    // Missing CreatorName when adding assets.
    let issues = check_new_asset_guids(&[2_000_100_000], None, &[], Some(&registry));
    assert_eq!(
        issues,
        vec![GuidIssue::MissingCreatorName {
            guid: 2_000_100_000
        }]
    );

    // CreatorName owns the range -> clean.
    assert!(
        check_new_asset_guids(
            &[2_000_100_000, 2_000_100_999],
            Some("Vadim"),
            &[],
            Some(&registry)
        )
        .is_empty()
    );

    // Legacy ModTool allocation from 1,400,000,000 collides with Pawel
    // Malecki's registered range.
    let issues = check_new_asset_guids(&[1_400_000_000], Some("Vadim"), &[], Some(&registry));
    assert_eq!(
        issues,
        vec![GuidIssue::OutsideCreatorRange {
            guid: 1_400_000_000,
            actual_owner: "Pawel Malecki".into(),
        }]
    );

    // Unregistered GUID inside the safe range.
    let issues = check_new_asset_guids(&[2_147_483_647], Some("Vadim"), &[], Some(&registry));
    // 2,147,483,647 is the reserved-for-special-cases range end; pick an
    // unregistered value instead.
    assert!(matches!(
        issues.as_slice(),
        [] | [GuidIssue::OutsideCreatorRange { .. }]
    ));
    let unregistered = (1_337_471_142..2_000_000_000)
        .find(|guid| registry.lookup(*guid).is_none())
        .expect("unregistered safe-range GUID exists");
    let issues = check_new_asset_guids(&[unregistered], Some("Vadim"), &[], Some(&registry));
    assert_eq!(issues, vec![GuidIssue::Unregistered { guid: unregistered }]);

    // Additional authorized reservations: a named reservation authorizes its
    // registered range; a range mapped to its registered owner is valid.
    let issues = check_new_asset_guids(
        &[1_400_000_000],
        Some("Vadim"),
        &[GuidRangeDeclaration::Name("Pawel Malecki".into())],
        Some(&registry),
    );
    assert!(issues.is_empty());
    let issues = check_new_asset_guids(
        &[1_400_000_000],
        Some("Vadim"),
        &[GuidRangeDeclaration::Range {
            start: 1_400_000_000,
            end: 1_400_000_010,
            owner: "Pawel Malecki".into(),
        }],
        Some(&registry),
    );
    assert!(issues.is_empty());
    let issues = check_new_asset_guids(
        &[1_400_000_000],
        Some("Vadim"),
        &[GuidRangeDeclaration::Range {
            start: 1_400_000_000,
            end: 1_400_000_010,
            owner: "Collaborator".into(),
        }],
        Some(&registry),
    );
    assert_eq!(
        issues,
        vec![GuidIssue::UnregisteredReservation {
            guid: 1_400_000_000,
            reservation: "Collaborator".into(),
        }]
    );

    // Without a registry only registry-independent checks run: personal range
    // and outside-safe-range still fail, a registered-owner check is skipped.
    let issues = check_new_asset_guids(&[2_000_100_000], Some("Vadim"), &[], None);
    assert!(issues.is_empty());
    let issues = check_new_asset_guids(&[2_001_000_000], Some("Vadim"), &[], None);
    assert_eq!(
        issues,
        vec![GuidIssue::PersonalUse {
            guid: 2_001_000_000
        }]
    );
    let issues = check_new_asset_guids(&[2_000_100_000], None, &[], None);
    assert_eq!(
        issues,
        vec![GuidIssue::MissingCreatorName {
            guid: 2_000_100_000
        }]
    );
}

#[test]
fn compiler_writes_modinfo_json_alongside_legacy_metadata() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("project");
    std::fs::create_dir_all(&project).unwrap();
    std::fs::copy(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../ModTool_5.5/ModTool/new_mods/ModToolLogo [Product].xml"),
        project.join("product.xml"),
    )
    .ok();
    if !project.join("product.xml").is_file() {
        std::fs::write(
            project.join("product.xml"),
            r#"<?xml version="1.0"?>
<ModOps>
<ModOp GUID="1010253" Type="replace" Path="/">
<Asset><Template>Product</Template><Values><Standard><GUID>1010253</GUID><Name>cotton</Name></Standard></Values></Asset>
</ModOp>
</ModOps>
"#,
        )
        .unwrap();
    }
    let modinfo = ModInfo::new("compile-test-vadim", "1.0.0", "Gameplay", "Compile Test")
        .with_creator("Vadim")
        .with_load_after_ids(["*"]);
    let options = CompileOptions::default()
        .with_metadata(ModMetadata::new("Product"))
        .with_modinfo(modinfo.clone());
    let out = dir.path().join("CompileTest");
    let outcome = compile_to_mod_folder_with(&project, &out, &options, &WriteOptions::default())
        .expect("compile succeeds");
    assert!(outcome.written.files.contains(&"modinfo.json".to_owned()));
    assert!(outcome.written.files.contains(&"modtool.tag".to_owned()));
    assert!(
        outcome
            .written
            .files
            .contains(&"data/config/export/main/asset/assets.xml".to_owned())
    );
    let written = std::fs::read_to_string(out.join("modinfo.json")).unwrap();
    let parsed = ModInfo::from_json_str(&written).unwrap();
    assert_eq!(parsed, modinfo);
    assert!(parsed.is_late_phase());
    assert_eq!(outcome.compiled.modinfo.as_ref(), Some(&modinfo));
}

#[test]
fn compiler_without_modinfo_does_not_write_it() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("project");
    std::fs::create_dir_all(&project).unwrap();
    std::fs::write(
        project.join("op.xml"),
        r#"<?xml version="1.0"?>
<ModOps>
<ModOp GUID="1010253" Type="replace" Path="/">
<Asset><Template>Product</Template><Values><Standard><GUID>1010253</GUID><Name>cotton</Name></Standard></Values></Asset>
</ModOp>
</ModOps>
"#,
    )
    .unwrap();
    let out = dir.path().join("LegacyOnly");
    let outcome = compile_to_mod_folder_with(
        &project,
        &out,
        &CompileOptions::default(),
        &WriteOptions::default(),
    )
    .expect("legacy compile succeeds");
    assert!(!outcome.written.files.contains(&"modinfo.json".to_owned()));
    assert!(!out.join("modinfo.json").exists());
    assert!(outcome.compiled.modinfo.is_none());
}

#[test]
fn store_install_generates_modinfo_and_journals_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("SourceMod");
    let assets = source.join(ASSETS_XML_RELATIVE_PATH);
    fs::create_dir_all(assets.parent().unwrap()).unwrap();
    fs::write(
        &assets,
        r#"<?xml version="1.0"?>
<ModOps>
<ModOp GUID='1010253' Type="Replace" Path="/">
<Asset><Template>Product</Template><Values><Standard><GUID>1010253</GUID><Name>cotton</Name></Standard></Values></Asset>
</ModOp>
</ModOps>
"#,
    )
    .unwrap();
    // A stale modinfo in the source must be replaced by the generated one.
    fs::write(source.join("modinfo.json"), "{\"ModID\":\"stale\"}").unwrap();

    let info = ModInfo::new("stored-mod-vadim", "2.0.0", "Buildings", "Stored Mod")
        .with_creator("Vadim")
        .with_load_after_ids(["*"]);
    let mods = dir.path().join("mods");
    let store = ModStore::new(&mods);
    let outcome = store
        .install(&InstallRequest::new(&source).with_modinfo(info.clone()))
        .expect("install succeeds");
    assert_eq!(outcome.modinfo.as_ref(), Some(&info));
    let file = outcome
        .files
        .iter()
        .find(|file| file.relative_path == "modinfo.json")
        .expect("modinfo.json is installed");
    assert_eq!(file.kind, ModFileKind::ModInfo);
    let installed = fs::read_to_string(mods.join("SourceMod/modinfo.json")).unwrap();
    assert_eq!(installed, info.to_json_string().unwrap());
    assert_eq!(ModInfo::from_json_str(&installed).unwrap(), info);
    // The rollback journal (InstallOutcome JSON) keeps the modinfo.
    let journal = outcome.journal_json().unwrap();
    let parsed = modtool_mods::InstallOutcome::from_journal_json(&journal).unwrap();
    assert_eq!(parsed, outcome);
    let rollback = store.rollback(&parsed).expect("journal rollback works");
    assert!(!mods.join("SourceMod").exists());
    let _ = rollback;
}

#[test]
fn store_install_rejects_invalid_modinfo_before_touching_disk() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("SourceMod");
    let assets = source.join(ASSETS_XML_RELATIVE_PATH);
    fs::create_dir_all(assets.parent().unwrap()).unwrap();
    fs::write(&assets, "<ModOps></ModOps>").unwrap();
    let bad = ModInfo::new("id-vadim", "1", "Gameplay", "Name");
    let mods = dir.path().join("mods");
    let store = ModStore::new(&mods);
    let error = store
        .install(&InstallRequest::new(&source).with_modinfo(bad))
        .unwrap_err();
    assert!(matches!(
        error,
        modtool_mods::StoreError::ModInfo(ModInfoError::InvalidVersion(_))
    ));
    assert!(!mods.join("SourceMod").exists());
}

#[test]
fn store_install_replaces_legacy_capital_j_modinfo() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("LegacyJsonMod");
    let assets = source.join(ASSETS_XML_RELATIVE_PATH);
    fs::create_dir_all(assets.parent().unwrap()).unwrap();
    fs::write(&assets, "<ModOps></ModOps>").unwrap();
    fs::write(
        source.join("modinfo.Json"),
        "{\"Version\":\"1\",\"ModID\":\"stale\"}",
    )
    .unwrap();

    let info = ModInfo::new(
        "legacy-replaced-vadim",
        "2.0.0",
        "Buildings",
        "Replaced Mod",
    );
    let mods = dir.path().join("mods");
    let store = ModStore::new(&mods);
    let outcome = store
        .install(&InstallRequest::new(&source).with_modinfo(info.clone()))
        .expect("install succeeds");
    let modinfo_files: Vec<_> = outcome
        .files
        .iter()
        .filter(|file| file.relative_path.eq_ignore_ascii_case("modinfo.json"))
        .collect();
    assert_eq!(modinfo_files.len(), 1, "{:?}", outcome.files);
    assert_eq!(modinfo_files[0].relative_path, "modinfo.json");
    assert_eq!(modinfo_files[0].kind, ModFileKind::ModInfo);
    let installed_dir = mods.join("LegacyJsonMod");
    assert_eq!(
        fs::read_to_string(installed_dir.join("modinfo.json")).unwrap(),
        info.to_json_string().unwrap()
    );
    let installed_names: Vec<String> = fs::read_dir(&installed_dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert!(
        installed_names.iter().any(|name| name == "modinfo.json"),
        "{installed_names:?}"
    );
    assert!(
        !installed_names
            .iter()
            .any(|name| name != "modinfo.json" && name.eq_ignore_ascii_case("modinfo.json")),
        "{installed_names:?}"
    );

    // Without generated modinfo the legacy capital-J file is copied and
    // classified as ModInfo; mods check recognizes it too.
    let copied_source = dir.path().join("LegacyJsonCopied");
    let copied_assets = copied_source.join(ASSETS_XML_RELATIVE_PATH);
    fs::create_dir_all(copied_assets.parent().unwrap()).unwrap();
    fs::write(&copied_assets, "<ModOps></ModOps>").unwrap();
    let legacy_info = ModInfo::new("legacy-json-vadim", "1.0.0", "Items", "Legacy JSON");
    fs::write(
        copied_source.join("modinfo.Json"),
        legacy_info.to_json_string().unwrap(),
    )
    .unwrap();
    let outcome = store
        .install(&InstallRequest::new(&copied_source))
        .expect("install succeeds");
    let modinfo_files: Vec<_> = outcome
        .files
        .iter()
        .filter(|file| file.relative_path.eq_ignore_ascii_case("modinfo.json"))
        .collect();
    assert_eq!(modinfo_files.len(), 1, "{:?}", outcome.files);
    assert_eq!(modinfo_files[0].relative_path, "modinfo.Json");
    assert_eq!(modinfo_files[0].kind, ModFileKind::ModInfo);
    let report = modtool_mods::check_mod_path(&copied_source, None);
    assert_eq!(
        report.modinfo.as_ref().map(|info| info.mod_id.as_str()),
        Some("legacy-json-vadim")
    );
    assert_eq!(
        report
            .modinfo_path
            .as_ref()
            .and_then(|path| path.file_name())
            .map(|name| name.to_string_lossy().into_owned()),
        Some("modinfo.Json".to_string())
    );
    assert!(
        !report
            .findings
            .iter()
            .any(|finding| finding.code == "modinfo_missing" || finding.code == "modinfo_invalid"),
        "{:?}",
        report.findings
    );
}

#[test]
fn development_object_aliases_and_deploy_path_expansion() {
    assert_eq!(DEFAULT_DEVELOPMENT_DEPLOY_PATH, "${annoMods}/${modName}");
    assert_eq!(DEVELOPMENT_FIELDS, ["Dependencies", "DeployPath", "Bundle"]);
    assert_eq!(DLC_DEPENDENCY_FIELDS, ["DLC", "Dependant"]);

    let development = Development::new()
        .with_dependencies(["dep-a", "dep-b"])
        .with_deploy_path("${annoMods}/${modName}")
        .with_bundle(["sub-mod", "https://example.invalid/bundle.zip"]);
    assert_eq!(
        development.deploy_path_or_default(),
        "${annoMods}/${modName}"
    );
    assert_eq!(
        development.expand_deploy_path("D:/mods", "Gameplay", "My Mod"),
        "D:/mods/[Gameplay] My Mod"
    );
    // Default path is used when DeployPath is absent.
    assert_eq!(
        Development::new().expand_deploy_path("D:/mods", "Gameplay", "My Mod"),
        "D:/mods/[Gameplay] My Mod"
    );
    assert_eq!(
        Development::new()
            .with_deploy_path("dist/${modName}-${annoMods}")
            .expand_deploy_path("out", "Items", "Test"),
        "dist/[Items] Test-out"
    );

    let info = ModInfo::new("dev-mod-vadim", "1.0.0", "Gameplay", "Dev Mod")
        .with_development(development.clone());
    info.validate().expect("Development is valid");
    let json = info.to_json_string().unwrap();
    let value: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(
        value["Development"],
        json!({
            "Dependencies": ["dep-a", "dep-b"],
            "DeployPath": "${annoMods}/${modName}",
            "Bundle": ["sub-mod", "https://example.invalid/bundle.zip"]
        })
    );
    assert!(value.get("OptionalDependencies").is_none());
    assert!(value.get("out").is_none());
    assert!(value.get("bundle").is_none());
    assert!(ModInfo::unknown_fields(&json).unwrap().is_empty());
    assert_eq!(ModInfo::from_json_str(&json).unwrap(), info);

    // Deprecated top-level aliases are accepted on parse, merged into
    // Development, and always serialized in the canonical Development form.
    let deprecated = r#"{
        "Version":"1.0.0","ModID":"alias-mod-vadim",
        "Category":{"English":"Gameplay"},"ModName":{"English":"Alias Mod"},
        "OptionalDependencies":["dep-a"],
        "out":"${annoMods}/custom",
        "bundle":["sub-mod"]
    }"#;
    assert!(ModInfo::unknown_fields(deprecated).unwrap().is_empty());
    assert!(
        ModInfo::unknown_top_level_fields(deprecated)
            .unwrap()
            .is_empty()
    );
    let parsed = ModInfo::from_json_str(deprecated).unwrap();
    parsed.validate().unwrap();
    let dev = parsed
        .development
        .as_ref()
        .expect("aliases create Development");
    assert_eq!(dev.dependencies, vec!["dep-a"]);
    assert_eq!(dev.deploy_path.as_deref(), Some("${annoMods}/custom"));
    assert_eq!(dev.bundle, vec!["sub-mod"]);
    let canonical = parsed.to_json_string().unwrap();
    let canonical_value: serde_json::Value = serde_json::from_str(&canonical).unwrap();
    assert_eq!(
        canonical_value["Development"],
        json!({
            "Dependencies": ["dep-a"],
            "DeployPath": "${annoMods}/custom",
            "Bundle": ["sub-mod"]
        })
    );
    assert!(canonical_value.get("OptionalDependencies").is_none());
    assert!(canonical_value.get("out").is_none());
    assert!(canonical_value.get("bundle").is_none());
    assert_eq!(ModInfo::from_json_str(&canonical).unwrap(), parsed);

    // Current Development fields win over deprecated aliases; the aliases
    // only fill pieces the Development object leaves unset.
    let both = r#"{
        "Version":"1.0.0","ModID":"both-mod-vadim",
        "Category":{"English":"Gameplay"},"ModName":{"English":"Both Mod"},
        "Development":{"DeployPath":"${annoMods}/current","Future":true},
        "OptionalDependencies":["legacy-dep"],
        "out":"${annoMods}/legacy",
        "bundle":["legacy-bundle"]
    }"#;
    let parsed = ModInfo::from_json_str(both).unwrap();
    let dev = parsed.development.as_ref().unwrap();
    assert_eq!(dev.deploy_path.as_deref(), Some("${annoMods}/current"));
    assert_eq!(dev.dependencies, vec!["legacy-dep"]);
    assert_eq!(dev.bundle, vec!["legacy-bundle"]);
    assert_eq!(
        ModInfo::unknown_fields(both).unwrap(),
        vec!["Development.Future".to_string()]
    );

    // Development validation.
    let info = ModInfo::new("dev-bad-vadim", "1.0.0", "Gameplay", "Dev Bad")
        .with_development(Development::new().with_dependencies([""]));
    assert_eq!(
        info.validate(),
        Err(ModInfoError::EmptyEntry {
            field: "Development.Dependencies",
            key: "list".into(),
        })
    );
    let info = ModInfo::new("dev-bad-vadim", "1.0.0", "Gameplay", "Dev Bad")
        .with_development(Development::new().with_bundle(["  "]));
    assert_eq!(
        info.validate(),
        Err(ModInfoError::EmptyEntry {
            field: "Development.Bundle",
            key: "list".into(),
        })
    );
    let info = ModInfo::new("dev-bad-vadim", "1.0.0", "Gameplay", "Dev Bad")
        .with_development(Development::new().with_deploy_path(" "));
    assert_eq!(
        info.validate(),
        Err(ModInfoError::EmptyEntry {
            field: "Development.DeployPath",
            key: "path".into(),
        })
    );

    // Null arrays are tolerated like the schema's ["array","null"] types.
    let nulls = r#"{"Version":"1.0.0","ModID":"null-vadim","Category":{"English":"A"},"ModName":{"English":"B"},"ModDependencies":null,"LoadAfterIds":null,"Development":{"Dependencies":null,"Bundle":null}}"#;
    let parsed = ModInfo::from_json_str(nulls).unwrap();
    parsed.validate().unwrap();
    assert!(parsed.mod_dependencies.is_empty());
    assert!(parsed.development.as_ref().unwrap().dependencies.is_empty());
}

#[test]
fn dlc_identifiers_and_invalid_dlc_warnings() {
    assert_eq!(ANNO_1800_DLC_IDS.len(), 24);
    assert_eq!(
        ANNO_1800_DLC_IDS.last().copied(),
        Some("Fiesta"),
        "2026 DLC list ends with Fiesta"
    );
    for new_dlc in [
        "Fiesta",
        "DragonGarden",
        "OldTown",
        "IndustryOrnaments",
        "SeasonalDecorations",
        "NewWorldRising",
        "EmpireOfTheSkies",
        "SeedsOfChange",
    ] {
        assert!(is_anno_1800_dlc(new_dlc), "{new_dlc}");
        assert!(ANNO_1800_DLC_IDS.contains(&new_dlc));
    }
    for not_1800 in [
        "PropheciesOfAsh",
        "TheHippodrome",
        "DawnOfTheDelta",
        "Seatower",
    ] {
        assert!(!is_anno_1800_dlc(not_1800), "{not_1800}");
    }
    assert!(is_anno_1800_dlc(" ThePassage "));

    // All 24 documented DLC identifiers validate and produce no warnings.
    let mut all = ModInfo::new("all-dlc-vadim", "1.0.0", "Gameplay", "All DLC");
    for id in ANNO_1800_DLC_IDS {
        all = all.with_dlc_dependency(id, DlcDependant::Required);
    }
    all.validate().expect("all documented DLCs are valid");
    let json = all.to_json_string().unwrap();
    assert!(ModInfo::dlc_declaration_warnings(&json).unwrap().is_empty());

    // An unknown DLC identifier is a check warning, not a metadata error.
    let unknown_only = r#"{"Version":"1.0.0","ModID":"m","Category":{"English":"A"},"ModName":{"English":"B"},"DLCDependencies":[{"DLC":"Seatower","Dependant":"partly"}]}"#;
    let info = ModInfo::from_json_str(unknown_only).unwrap();
    info.validate()
        .expect("unknown DLC identifier is warning-only");
    let warnings = ModInfo::dlc_declaration_warnings(unknown_only).unwrap();
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(warnings[0].contains("Seatower") && warnings[0].contains("Anno 1800"));
    // Anno 117-only DLCs are not accepted for Anno 1800.
    let anno117 = r#"{"Version":"1.0.0","ModID":"m","Category":{"English":"A"},"ModName":{"English":"B"},"DLCDependencies":[{"DLC":"PropheciesOfAsh","Dependant":"required"}]}"#;
    let warnings = ModInfo::dlc_declaration_warnings(anno117).unwrap();
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(warnings[0].contains("PropheciesOfAsh"));

    // Invalid Dependant is parsed leniently, preserved for reporting and
    // rejected by the strict validation API.
    let invalid = r#"{"Version":"1.0.0","ModID":"m","Category":{"English":"A"},"ModName":{"English":"B"},"DLCDependencies":[{"DLC":"ThePassage","Dependant":"maybe"}]}"#;
    let info = ModInfo::from_json_str(invalid).unwrap();
    assert_eq!(info.dlc_dependencies[0].dependant, DlcDependant::Invalid);
    assert_eq!(info.dlc_dependencies[0].raw_dependant(), Some("maybe"));
    assert!(!info.dlc_dependencies[0].dependant.is_valid());
    assert!(matches!(
        info.validate(),
        Err(ModInfoError::InvalidDlcDependant { .. })
    ));
    let warnings = ModInfo::dlc_declaration_warnings(invalid).unwrap();
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(warnings[0].contains("maybe") && warnings[0].contains("Dependant"));
    // Round-trip keeps the raw invalid value.
    let canonical = info.to_json_string().unwrap();
    assert!(canonical.contains("\"Dependant\": \"maybe\""));
    assert_eq!(ModInfo::from_json_str(&canonical).unwrap(), info);

    // Strict parsers (CLI/GUI flag parsing) reject unknown Dependant values.
    assert!("maybe".parse::<DlcDependant>().is_err());
    assert_eq!(
        "partly".parse::<DlcDependant>().unwrap(),
        DlcDependant::Partly
    );
    assert_eq!(DlcDependant::Invalid.as_str(), "invalid");
    assert_eq!(
        DlcDependency::new("ThePassage", DlcDependant::AtLeastOneRequired),
        DlcDependency::new("ThePassage", DlcDependant::AtLeastOneRequired)
    );

    // Mixed invalid DLC declarations produce one warning each.
    let broken = r#"{"Version":"1.0.0","ModID":"m","Category":{"English":"A"},"ModName":{"English":"B"},"DLCDependencies":[{"DLC":"ThePassage","Dependant":"required"},{"DLC":"ThePassage","Dependant":"partly"},{"DLC":"PropheciesOfAsh","Dependant":"required"},{"DLC":"","Dependant":"required"},{"DLC":"Botanica"},{"Dependant":"required"},47]}"#;
    let info = ModInfo::from_json_str(broken).unwrap();
    assert!(info.validate().is_err());
    let warnings = ModInfo::dlc_declaration_warnings(broken).unwrap();
    for needle in [
        "duplicates DLC \"ThePassage\"",
        "PropheciesOfAsh",
        "must not be empty",
        "missing Dependant",
        "missing DLC",
        "must be an object",
    ] {
        assert!(
            warnings.iter().any(|warning| warning.contains(needle)),
            "{needle}: {warnings:?}"
        );
    }
    // Wrong container type is lenient at parse time and warns.
    let not_array = r#"{"Version":"1.0.0","ModID":"m","Category":{"English":"A"},"ModName":{"English":"B"},"DLCDependencies":{"DLC":"ThePassage","Dependant":"required"}}"#;
    let info = ModInfo::from_json_str(not_array).unwrap();
    assert!(info.dlc_dependencies.is_empty());
    let warnings = ModInfo::dlc_declaration_warnings(not_array).unwrap();
    assert_eq!(
        warnings,
        vec!["DLCDependencies must be an array".to_string()]
    );
    let null_dlc = r#"{"Version":"1.0.0","ModID":"m","Category":{"English":"A"},"ModName":{"English":"B"},"DLCDependencies":null}"#;
    assert!(
        ModInfo::from_json_str(null_dlc)
            .unwrap()
            .dlc_dependencies
            .is_empty()
    );
    assert!(
        ModInfo::dlc_declaration_warnings(null_dlc)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn guid_range_declarations_validate_forms_and_report_unknown_fields() {
    let json = r#"{
        "Version":"1.0.0","ModID":"ranges-vadim",
        "Category":{"English":"Gameplay"},"ModName":{"English":"Ranges"},
        "GuidRanges":["Vadim",{"1500000000":"Collaborator"},{"1500000100-1500000199":"Collaborator"}]
    }"#;
    let info = ModInfo::from_json_str(json).unwrap();
    info.validate().unwrap();
    assert_eq!(
        info.guid_ranges,
        vec![
            GuidRangeDeclaration::Name("Vadim".into()),
            GuidRangeDeclaration::Range {
                start: 1_500_000_000,
                end: 1_500_000_000,
                owner: "Collaborator".into(),
            },
            GuidRangeDeclaration::Range {
                start: 1_500_000_100,
                end: 1_500_000_199,
                owner: "Collaborator".into(),
            },
        ]
    );
    assert_eq!(
        ModInfo::from_json_str(&info.to_json_string().unwrap()).unwrap(),
        info
    );

    let base = |ranges: &str| {
        format!(
            r#"{{"Version":"1.0.0","ModID":"m","Category":{{"English":"A"}},"ModName":{{"English":"B"}},"GuidRanges":{ranges}}}"#
        )
    };
    for bad in [
        r#"["  "]"#,
        r#"[{"1500000000":""}]"#,
        r#"[{"1500000000":"   "}]"#,
        r#"[{"200-100":"Collaborator"}]"#,
        r#"[{"abc":"Collaborator"}]"#,
        r#"[{"-5":"Collaborator"}]"#,
        r#"[{"100 - 200":"Collaborator"}]"#,
        r#"[{"1":"A","2":"B"}]"#,
        r#"[{}]"#,
        r#"[{"1500000000":5}]"#,
        r#"[5]"#,
        r#"{"Vadim":"x"}"#,
    ] {
        assert!(
            ModInfo::from_json_str(&base(bad)).is_err(),
            "{bad} must be rejected"
        );
    }
    // Programmatically constructed invalid declarations fail validate().
    let info =
        ModInfo::new("m", "1.0.0", "A", "B").with_guid_ranges(vec![GuidRangeDeclaration::Range {
            start: 200,
            end: 100,
            owner: "A".into(),
        }]);
    assert!(matches!(
        info.validate(),
        Err(ModInfoError::InvalidGuidRange(_))
    ));
    let info = ModInfo::new("m", "1.0.0", "A", "B")
        .with_guid_ranges(vec![GuidRangeDeclaration::Name(" ".into())]);
    assert!(matches!(
        info.validate(),
        Err(ModInfoError::InvalidGuidRange(_))
    ));
    let info =
        ModInfo::new("m", "1.0.0", "A", "B").with_guid_ranges(vec![GuidRangeDeclaration::Range {
            start: 100,
            end: 200,
            owner: "  ".into(),
        }]);
    assert!(matches!(
        info.validate(),
        Err(ModInfoError::InvalidGuidRange(_))
    ));

    // Unknown properties: top-level, Development and DLC entry; `Image` is
    // deprecated but known.
    for field in [
        "Development",
        "OptionalDependencies",
        "out",
        "bundle",
        "Image",
    ] {
        assert!(KNOWN_TOP_LEVEL_FIELDS.contains(&field), "{field}");
    }
    let unknown = r#"{
        "Version":"1.0.0","ModID":"m","Category":{"English":"A"},"ModName":{"English":"B"},
        "FutureField": 1,
        "Image": "AAAA",
        "Development": {"DeployPath": "x", "Future": true},
        "DLCDependencies": [{"DLC":"ThePassage","Dependant":"required","Extra": 2}]
    }"#;
    let mut fields = ModInfo::unknown_fields(unknown).unwrap();
    fields.sort();
    assert_eq!(
        fields,
        vec![
            "DLCDependencies[0].Extra".to_string(),
            "Development.Future".to_string(),
            "FutureField".to_string(),
        ]
    );
    assert_eq!(
        ModInfo::unknown_top_level_fields(unknown).unwrap(),
        vec!["FutureField".to_string()]
    );
    let parsed = ModInfo::from_json_str(unknown).unwrap();
    assert_eq!(parsed.image.as_deref(), Some("AAAA"));
}

#[test]
fn guid_registry_snapshot_and_simon_sah_row() {
    // The live 2026-12-29 table adds Simon-SAH (1.800.180.000-1.800.180.999).
    let registry = registry().expect("registry snapshot present");
    assert_eq!(registry.mode, GuidRegistryMode::Live);
    let simon = registry.lookup(1_800_180_000).expect("Simon-SAH row");
    assert_eq!(simon.owner, "Simon-SAH");
    assert_eq!((simon.start, simon.end), (1_800_180_000, 1_800_180_999));
    assert_eq!(
        registry.ranges_for_owner("Simon-SAH")[0].start,
        1_800_180_000
    );

    // creator_key normalizes annotations/case/punctuation.
    assert_eq!(creator_key("Vadim"), "vadim");
    assert_eq!(creator_key("*Personal use*"), "personaluse");
    assert_eq!(
        creator_key("Taludas (Noblesse oblige pop levels)"),
        "taludas"
    );
    assert_eq!(creator_key("  "), "");
    assert!(
        registry
            .ranges_for_owner("Taludas")
            .iter()
            .any(|range| range.start <= 1_999_000_000 && 1_999_000_000 <= range.end),
        "annotated registry row matches plain creator key"
    );

    // The crate-embedded snapshot is byte-identical to the research snapshot
    // and is exposed in Snapshot (bundled) mode.
    let path = registry_path();
    if path.is_file() {
        let on_disk = fs::read_to_string(&path).unwrap();
        assert_eq!(
            on_disk, BUNDLED_1800_GUID_RANGES,
            "_research/guid-ranges/1800-guids.md must stay in sync with src/1800-guids.md"
        );
    }
    let bundled = GuidRangeRegistry::bundled_1800();
    assert_eq!(bundled.mode, GuidRegistryMode::Snapshot);
    assert!(bundled.is_snapshot());
    assert!(!registry.is_snapshot());
    assert_eq!(bundled.ranges.len(), registry.ranges.len());
    assert_eq!(bundled.lookup(1_800_180_000).unwrap().owner, "Simon-SAH");
    assert_eq!(bundled.safe().start, *SAFE_GUID_RANGE.start());
    assert_eq!(bundled.personal().end, *PERSONAL_GUID_RANGE.end());
}

#[test]
fn publication_checks_use_creator_key_special_ranges_and_snapshot_mode() {
    let registry = registry().expect("registry snapshot present");

    // A registered reservation below the safe range is valid for its owner
    // (rule: outside safe range *without a registered reservation*).
    assert!(
        check_new_asset_guids(&[900_000], Some("Spice it Up"), &[], Some(&registry)).is_empty()
    );
    assert_eq!(
        check_new_asset_guids(&[900_000], Some("Vadim"), &[], Some(&registry)),
        vec![GuidIssue::OutsideCreatorRange {
            guid: 900_000,
            actual_owner: "Spice it Up".into(),
        }]
    );

    // Annotated registry names match the plain CreatorName.
    let annotated = registry.lookup(601_387).expect("annotated Taludas row");
    assert_eq!(annotated.owner, "Taludas (Noblesse oblige pop levels)");
    assert!(check_new_asset_guids(&[601_387], Some("Taludas"), &[], Some(&registry)).is_empty());
    assert_eq!(
        check_new_asset_guids(&[601_387], Some("Vadim"), &[], Some(&registry)),
        vec![GuidIssue::OutsideCreatorRange {
            guid: 601_387,
            actual_owner: "Taludas (Noblesse oblige pop levels)".into(),
        }]
    );
    // The plain Taludas row (1.999.000.000-1.999.999.999) matches too.
    assert!(
        check_new_asset_guids(&[1_999_000_000], Some("Taludas"), &[], Some(&registry)).is_empty()
    );

    // Special-purpose reservations are informational in annomod, not
    // ownership errors.
    let reserved = registry.lookup(2_147_480_000).unwrap();
    assert!(reserved.is_special());
    assert!(
        check_new_asset_guids(&[2_147_480_000], Some("Vadim"), &[], Some(&registry)).is_empty()
    );
    assert!(check_new_asset_guids(&[2_147_480_000], None, &[], Some(&registry)).is_empty());
    let personal_range = registry.personal();
    assert!(personal_range.is_special());
    assert!(
        check_new_asset_guids(&[2_001_000_000], Some("Vadim"), &[], Some(&registry)).contains(
            &GuidIssue::PersonalUse {
                guid: 2_001_000_000
            }
        )
    );

    // Bundled snapshot mode: unknown/unregistered entries are skipped, known
    // reservations are still checked, personal-use GUIDs still fail.
    let bundled = GuidRangeRegistry::bundled_1800();
    let unregistered = 1_337_480_000u32;
    assert!(registry.lookup(unregistered).is_none());
    assert!(
        check_new_asset_guids(&[unregistered], Some("Vadim"), &[], Some(&bundled)).is_empty(),
        "snapshot mode skips GUIDs absent from the snapshot"
    );
    assert_eq!(
        check_new_asset_guids(&[unregistered], Some("Vadim"), &[], Some(&registry)),
        vec![GuidIssue::Unregistered { guid: unregistered }]
    );
    assert_eq!(
        check_new_asset_guids(&[1_400_000_000], Some("Vadim"), &[], Some(&bundled)),
        vec![GuidIssue::OutsideCreatorRange {
            guid: 1_400_000_000,
            actual_owner: "Pawel Malecki".into(),
        }]
    );
    assert!(check_new_asset_guids(&[2_000_100_000], Some("Vadim"), &[], Some(&bundled)).is_empty());
    assert_eq!(
        check_new_asset_guids(&[2_001_000_001], Some("Vadim"), &[], Some(&bundled)),
        vec![GuidIssue::PersonalUse {
            guid: 2_001_000_001
        }]
    );
    // Unknown reservations are not rejected in snapshot mode; ownership of a
    // known range still falls through to the ownership check.
    let unknown_range = [GuidRangeDeclaration::Range {
        start: 1_400_000_000,
        end: 1_400_000_010,
        owner: "Collaborator".into(),
    }];
    assert_eq!(
        check_new_asset_guids(
            &[1_400_000_000],
            Some("Vadim"),
            &unknown_range,
            Some(&bundled)
        ),
        vec![GuidIssue::OutsideCreatorRange {
            guid: 1_400_000_000,
            actual_owner: "Pawel Malecki".into(),
        }]
    );
    assert_eq!(
        check_new_asset_guids(
            &[1_400_000_000],
            Some("Vadim"),
            &unknown_range,
            Some(&registry)
        ),
        vec![GuidIssue::UnregisteredReservation {
            guid: 1_400_000_000,
            reservation: "Collaborator".into(),
        }]
    );
}

#[test]
fn guid_declaration_validation_live_and_snapshot() {
    let registry = registry().expect("registry snapshot present");
    let bundled = GuidRangeRegistry::bundled_1800();

    // Live registry: names must exist; explicit ranges must be completely
    // covered by registered ranges of the declared owner.
    assert!(validate_guid_range_declarations(&[], &registry).is_empty());
    assert!(
        validate_guid_range_declarations(
            &[
                GuidRangeDeclaration::Name("Vadim".into()),
                GuidRangeDeclaration::Name("Taludas".into()),
                GuidRangeDeclaration::Range {
                    start: 1_400_000_000,
                    end: 1_400_000_010,
                    owner: "Pawel Malecki".into(),
                },
                GuidRangeDeclaration::Range {
                    start: 2_000_100_000,
                    end: 2_000_100_999,
                    owner: "Vadim".into(),
                },
            ],
            &registry
        )
        .is_empty()
    );
    assert_eq!(
        validate_guid_range_declarations(
            &[GuidRangeDeclaration::Name("Unknown Person".into())],
            &registry
        ),
        vec![GuidDeclarationIssue::UnknownOrUncovered {
            owner: "Unknown Person".into()
        }]
    );
    // Special-purpose reservations cannot be declared as authorization.
    assert_eq!(
        validate_guid_range_declarations(
            &[GuidRangeDeclaration::Name("Personal use".into())],
            &registry
        ),
        vec![GuidDeclarationIssue::UnknownOrUncovered {
            owner: "Personal use".into()
        }]
    );
    // Range extending past the owner's registered range is not covered.
    assert_eq!(
        validate_guid_range_declarations(
            &[GuidRangeDeclaration::Range {
                start: 1_400_000_000,
                end: 1_400_100_000,
                owner: "Pawel Malecki".into(),
            }],
            &registry
        ),
        vec![GuidDeclarationIssue::UnknownOrUncovered {
            owner: "Pawel Malecki".into()
        }]
    );
    assert_eq!(
        validate_guid_range_declarations(
            &[GuidRangeDeclaration::Range {
                start: 1_400_000_000,
                end: 1_400_000_010,
                owner: "Collaborator".into(),
            }],
            &registry
        ),
        vec![GuidDeclarationIssue::UnknownOrUncovered {
            owner: "Collaborator".into()
        }]
    );

    // Snapshot mode: unknown reservations are skipped; explicit ranges that
    // contradict known reservations are errors.
    assert!(
        validate_guid_range_declarations(
            &[GuidRangeDeclaration::Name("Future Creator".into())],
            &bundled
        )
        .is_empty()
    );
    assert!(
        validate_guid_range_declarations(
            &[GuidRangeDeclaration::Range {
                start: 1_400_000_000,
                end: 1_400_000_010,
                owner: "Pawel Malecki".into(),
            }],
            &bundled
        )
        .is_empty()
    );
    assert_eq!(
        validate_guid_range_declarations(
            &[GuidRangeDeclaration::Range {
                start: 1_400_000_000,
                end: 1_400_000_010,
                owner: "Collaborator".into(),
            }],
            &bundled
        ),
        vec![GuidDeclarationIssue::ConflictsWithKnownReservation {
            owner: "Collaborator".into(),
            conflicting_owner: "Pawel Malecki".into(),
        }]
    );
    // An unregistered interval that overlaps nothing known is skipped in
    // snapshot mode (may be a newer registration).
    let unregistered_range = [GuidRangeDeclaration::Range {
        start: 1_337_480_000,
        end: 1_337_480_010,
        owner: "Future Creator".into(),
    }];
    assert!(validate_guid_range_declarations(&unregistered_range, &bundled).is_empty());
    assert_eq!(
        validate_guid_range_declarations(&unregistered_range, &registry),
        vec![GuidDeclarationIssue::UnknownOrUncovered {
            owner: "Future Creator".into()
        }]
    );
}
