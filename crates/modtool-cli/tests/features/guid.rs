use super::*;

#[test]
fn guid_scan_reports_duplicates_and_separator_folders() {
    let temp = tempdir().unwrap();
    let mods = temp.path().join("mods");
    let assets = |name: &str| {
        mods.join(name)
            .join("data/config/export/main/asset/assets.xml")
    };
    let asset_xml = |guids: &[(&str, &str)]| -> String {
        let mut xml = String::from("<ModOps>");
        for (guid, info) in guids {
            xml.push_str(&format!(
                "<ModOp Type=\"replace\" GUID=\"{guid}\"><Asset><Template>Product</Template><Values><Standard><GUID>{guid}</GUID><InfoDescription>{info}</InfoDescription></Standard></Values></Asset></ModOp>"
            ));
        }
        xml.push_str("</ModOps>");
        xml
    };
    write_file(&assets("ModA"), asset_xml(&[("1500000001", "1500000002")]));
    write_file(&assets("ModB"), asset_xml(&[("1500000001", "1500000003")]));
    write_file(&assets("ModC"), asset_xml(&[("1500000002", "1500000004")]));
    // Same-mod duplicate: two assets share GUID 1500000009.
    write_file(
        &assets("ModD"),
        asset_xml(&[("1500000009", "1500000010"), ("1500000009", "1500000011")]),
    );
    // Separator folder skipped by ISSEPMOD.
    write_file(
        &assets("_yard_Test"),
        asset_xml(&[("1500000001", "1500000002")]),
    );
    // Folder without assets.xml is ignored.
    fs::create_dir_all(mods.join("NoAssets")).unwrap();
    // DTD is refused by the parser -> warning.
    write_file(&assets("BadMod"), "<!DOCTYPE ModOps><ModOps></ModOps>");

    let output = run_ok(&["features", "guid-scan", s(&mods), "--json"]);
    let report = json_stdout(&output);
    assert_eq!(report["root"].as_str().unwrap(), s(&mods));
    assert_eq!(report["mods_scanned"], 4);
    assert_eq!(report["skipped_sep_mods"][0], "_yard_Test (Ship yard)");
    assert!(
        !report["warnings"].as_array().unwrap().is_empty(),
        "{report}"
    );
    assert_eq!(report["duplicate_count"], 3, "{report}");
    let duplicates = report["duplicate_guids"].as_array().unwrap();
    let find = |guid: u64, mod_name: &str| -> &Value {
        duplicates
            .iter()
            .find(|entry| entry["guid"] == guid && entry["mod_name"] == mod_name)
            .unwrap_or_else(|| panic!("missing duplicate {guid} in {mod_name}: {duplicates:?}"))
    };
    let cross = find(1_500_000_001, "ModB");
    assert_eq!(cross["first_mod"], "ModA");
    assert_eq!(cross["field"], "GUID");
    assert_eq!(cross["first_field"], "GUID");
    assert_eq!(cross["same_mod"], false);
    let info_cross = find(1_500_000_002, "ModC");
    assert_eq!(info_cross["first_mod"], "ModA");
    assert_eq!(info_cross["field"], "GUID");
    assert_eq!(info_cross["first_field"], "InfoDescription");
    assert_eq!(info_cross["same_mod"], false);
    let same = find(1_500_000_009, "ModD");
    assert_eq!(same["first_mod"], "ModD");
    assert_eq!(same["same_mod"], true);

    // Text output.
    let output = run_ok(&["features", "guid-scan", s(&mods)]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("guid-scan: 4 mod(s) scanned"), "{stdout}");
    assert!(stdout.contains("3 duplicate(s)"), "{stdout}");
    assert!(stdout.contains("_yard_Test (Ship yard)"), "{stdout}");

    // Empty folder: no mods, no duplicates.
    let empty = temp.path().join("empty-mods");
    fs::create_dir_all(&empty).unwrap();
    let report = json_stdout(&run_ok(&["features", "guid-scan", s(&empty), "--json"]));
    assert_eq!(report["mods_scanned"], 0);
    assert_eq!(report["duplicate_count"], 0);

    let stderr = run_err(&["features", "guid-scan", s(&temp.path().join("missing"))]);
    assert!(
        stderr.contains("mods folder is not a directory"),
        "{stderr}"
    );
}

#[test]
fn guid_check_reports_used_collisions_duplicates_and_ranges() {
    let temp = tempdir().unwrap();
    let mods = temp.path().join("mods");
    let assets = |name: &str| {
        mods.join(name)
            .join("data/config/export/main/asset/assets.xml")
    };
    let mod_assets = |guids: &[&str]| -> String {
        let mut xml = String::from("<ModOps>");
        for guid in guids {
            xml.push_str(&format!(
                "<ModOp Type=\"replace\" GUID=\"{guid}\"><Asset><Template>Product</Template><Values><Standard><GUID>{guid}</GUID></Standard></Values></Asset></ModOp>"
            ));
        }
        xml.push_str("</ModOps>");
        xml
    };
    write_file(&assets("ModA"), mod_assets(&["1500000001", "1500000003"]));
    write_file(&assets("ModB"), mod_assets(&["1500000002", "1500000003"]));

    // Cache: 5 valid unique entries, one duplicate line and one invalid line.
    let cache = temp.path().join("guids.cache");
    write_file(
        &cache,
        "1700009001\r\n1500000001\r\n1500000001\r\nnot-a-guid\r\n150\r\n2120000000\r\n2147483647\r\n",
    );
    // Docklands texts: 1700009001 is already reserved (collision), 1500000002 is
    // new, 100 is below the base and ignored.
    let texts = temp.path().join("texts_english.xml");
    write_file(
        &texts,
        "<Texts>\
         <Text><GUID>1700009001</GUID><Text>Reserved shared</Text></Text>\
         <Text><GUID>1500000002</GUID><Text>Added</Text></Text>\
         <Text><GUID>100</GUID><Text>Below base</Text></Text>\
         </Texts>",
    );

    let asset_file = temp.path().join("extra-assets.xml");
    write_file(
        &asset_file,
        "<Assets>\
         <Asset><Values><Standard><GUID>1500000001</GUID><InfoDescription>1010017</InfoDescription></Standard></Values></Asset>\
         <Asset><Skin><SkinName>1500000001</SkinName><SkinDescription>1010196</SkinDescription></Skin><Values><Standard><GUID>2120000000</GUID></Standard></Values></Asset>\
         <Asset><Values><Standard><GUID>2147483647</GUID></Standard></Values></Asset>\
         </Assets>",
    );
    let texts_file = temp.path().join("texts_french.xml");
    write_file(
        &texts_file,
        "<Texts>\
         <Text><GUID>1500000002</GUID><Text>Bonjour</Text></Text>\
         <Text><GUID>1500000002</GUID><Text>Salut</Text></Text>\
         <Text><GUID>0</GUID><Text>Zero</Text></Text>\
         </Texts>",
    );

    let output = run_ok(&[
        "features",
        "guid-check",
        s(&mods),
        s(&cache),
        s(&asset_file),
        s(&texts_file),
        "--guid",
        "1500000001",
        "--guid",
        "1499999999",
        "--docklands-texts",
        s(&texts),
        "--json",
    ]);
    let report = json_stdout(&output);
    assert_eq!(report["base_guid"], 1_400_000_000u64);
    assert_eq!(report["guid_range"]["low"], 1_400_000_000u64);
    assert_eq!(report["guid_range"]["display_max"], 2_100_000_000u64);
    assert_eq!(
        report["guid_range"]["valid_max_exclusive"],
        2_147_483_647u64
    );

    // Used-GUID registry: 19 reserved + 1 Docklands text + 4 net cache entries.
    let used = &report["used"];
    assert_eq!(used["source"], "cache");
    assert_eq!(used["cache"].as_str().unwrap(), s(&cache));
    assert_eq!(used["docklands_texts"].as_str().unwrap(), s(&texts));
    assert_eq!(used["base_guid"], 1_400_000_000u64);
    assert_eq!(used["max_guid"], 4_294_967_295u64);
    assert_eq!(used["cache_entries"], 5);
    assert_eq!(used["reserved"], 19);
    assert_eq!(used["docklands_guids"], 1);
    assert_eq!(used["skipped_cache_lines"], 2);
    assert_eq!(used["total"], 24);
    let used_guids = used["guids"].as_array().unwrap();
    assert_eq!(used_guids.len(), 24);
    for expected in [
        150u64,
        1_500_000_001,
        1_500_000_002,
        1_700_009_001,
        2_147_483_647u64,
        2_120_000_000u64,
    ] {
        assert!(
            used_guids.iter().any(|guid| guid == expected),
            "missing used GUID {expected}: {used_guids:?}"
        );
    }
    let collisions = used["collisions"].as_array().unwrap();
    assert_eq!(collisions.len(), 1, "{collisions:?}");
    assert_eq!(collisions[0]["guid"], 1_700_009_001u64);
    let sources = collisions[0]["sources"].as_array().unwrap();
    assert_eq!(sources.len(), 3, "{sources:?}");
    for expected in ["legacy-builtin", "guids.cache", s(&texts)] {
        assert!(
            sources.iter().any(|source| source == expected),
            "missing collision source {expected}: {sources:?}"
        );
    }
    let range_problems = used["range_problems"].as_array().unwrap();
    assert_eq!(range_problems.len(), 3, "{range_problems:?}");
    let used_range = |guid: u64| -> String {
        range_problems
            .iter()
            .find(|entry| entry["guid"] == guid)
            .and_then(|entry| entry["reason"].as_str())
            .unwrap_or_else(|| panic!("missing range problem for {guid}: {range_problems:?}"))
            .to_owned()
    };
    assert_eq!(used_range(150), "below_base");
    assert_eq!(used_range(2_147_483_647), "above_valid_max");
    assert_eq!(used_range(2_120_000_000), "above_display_max");

    // Mods folder: GUIDCHECK matches plus SCANDOUBLEGUIDS cross-mod duplicate.
    let mods_json = report["mods"].as_array().unwrap();
    assert_eq!(mods_json.len(), 1);
    let dir = &mods_json[0];
    assert_eq!(dir["dir"].as_str().unwrap(), s(&mods));
    let check = &dir["guidcheck"];
    assert_eq!(
        check["check_guids"],
        serde_json::json!([1_500_000_001u64, 1_499_999_999u64])
    );
    assert_eq!(check["scanned"], 2);
    assert_eq!(
        check["matches"],
        serde_json::json!([{"guid": 1_500_000_001u64, "mod_name": "ModA"}])
    );
    assert_eq!(check["warnings"], serde_json::json!([]));
    let duplicates = &dir["duplicates"];
    assert_eq!(duplicates["mods_scanned"], 2);
    assert_eq!(duplicates["duplicate_count"], 1);
    assert_eq!(
        duplicates["duplicate_guids"][0],
        serde_json::json!({
            "guid": 1_500_000_003u64,
            "mod_name": "ModB",
            "first_mod": "ModA",
            "field": "GUID",
            "first_field": "GUID",
            "same_mod": false,
        })
    );
    assert_eq!(duplicates["skipped_sep_mods"], serde_json::json!([]));
    assert_eq!(duplicates["warnings"], serde_json::json!([]));

    // Positional files: cache, assets XML, texts XML.
    let files = report["files"].as_array().unwrap();
    assert_eq!(files.len(), 3);
    assert_eq!(files[0]["kind"], "cache");
    assert_eq!(files[0]["path"].as_str().unwrap(), s(&cache));
    assert_eq!(files[0]["entries"], 5);
    assert_eq!(files[0]["skipped_lines"], 2);
    assert_eq!(
        files[0]["used_guids"],
        serde_json::json!([
            150u64,
            1_500_000_001,
            1_700_009_001,
            2_120_000_000u64,
            2_147_483_647u64
        ])
    );
    assert_eq!(files[0]["duplicates"], serde_json::json!([]));
    let cache_range = files[0]["range_problems"].as_array().unwrap();
    assert_eq!(cache_range.len(), 3, "{cache_range:?}");
    assert!(
        cache_range
            .iter()
            .all(|entry| entry["fields"] == serde_json::json!(["cache"]))
    );

    assert_eq!(files[1]["kind"], "assets");
    assert_eq!(files[1]["path"].as_str().unwrap(), s(&asset_file));
    assert_eq!(files[1]["occurrences"], 6);
    assert_eq!(
        files[1]["used_guids"],
        serde_json::json!([
            1_010_017u64,
            1_010_196,
            1_500_000_001,
            2_120_000_000u64,
            2_147_483_647u64
        ])
    );
    assert_eq!(
        files[1]["duplicates"],
        serde_json::json!([{
            "guid": 1_500_000_001u64,
            "count": 2,
            "fields": ["Skin/SkinName", "Standard/GUID"],
        }])
    );
    let asset_range = files[1]["range_problems"].as_array().unwrap();
    assert_eq!(asset_range.len(), 4, "{asset_range:?}");
    let asset_problem = |guid: u64| -> &Value {
        asset_range
            .iter()
            .find(|entry| entry["guid"] == guid)
            .unwrap_or_else(|| panic!("missing asset range problem {guid}: {asset_range:?}"))
    };
    assert_eq!(asset_problem(1_010_017)["reason"], "below_base");
    assert_eq!(
        asset_problem(1_010_017)["fields"],
        serde_json::json!(["Standard/InfoDescription"])
    );
    assert_eq!(asset_problem(1_010_196)["reason"], "below_base");
    assert_eq!(
        asset_problem(1_010_196)["fields"],
        serde_json::json!(["Skin/SkinDescription"])
    );
    assert_eq!(asset_problem(2_147_483_647)["reason"], "above_valid_max");
    assert_eq!(asset_problem(2_120_000_000)["reason"], "above_display_max");
    assert_eq!(
        asset_problem(2_120_000_000)["fields"],
        serde_json::json!(["Standard/GUID"])
    );

    assert_eq!(files[2]["kind"], "texts");
    assert_eq!(files[2]["path"].as_str().unwrap(), s(&texts_file));
    assert_eq!(files[2]["occurrences"], 3);
    assert_eq!(
        files[2]["used_guids"],
        serde_json::json!([0u64, 1_500_000_002])
    );
    assert_eq!(
        files[2]["duplicates"],
        serde_json::json!([{
            "guid": 1_500_000_002u64,
            "count": 2,
            "fields": ["Text/GUID"],
        }])
    );
    assert_eq!(
        files[2]["range_problems"],
        serde_json::json!([{
            "guid": 0u64,
            "reason": "zero",
            "fields": ["Text/GUID"],
        }])
    );

    // Text output.
    let output = run_ok(&[
        "features",
        "guid-check",
        s(&mods),
        s(&cache),
        s(&asset_file),
        s(&texts_file),
        "--guid",
        "1500000001",
        "--docklands-texts",
        s(&texts),
    ]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("guid-check: 1 mods folder(s), 3 file(s), base 1400000000"),
        "{stdout}"
    );
    assert!(
        stdout.contains("used GUIDs: 24 (source cache, cache entries 5, reserved 19, docklands +1, skipped cache lines 2)"),
        "{stdout}"
    );
    assert!(stdout.contains("collision: 1700009001 <-"), "{stdout}");
    assert!(stdout.contains("range: 150 (below_base)"), "{stdout}");
    assert!(
        stdout.contains("guidcheck: 2 mod(s) scanned, 1 match(es)"),
        "{stdout}"
    );
    assert!(stdout.contains("match: 1500000001 in ModA"), "{stdout}");
    assert!(
        stdout.contains("duplicates: 2 mod(s) scanned, 1 duplicate(s)"),
        "{stdout}"
    );
    assert!(
        stdout.contains("duplicate: 1500000003 in ModB (GUID; first ModA GUID)"),
        "{stdout}"
    );
    assert!(stdout.contains("5 entries, 2 skipped line(s)"), "{stdout}");
    assert!(
        stdout.contains("6 occurrences, 5 unique GUID(s)"),
        "{stdout}"
    );
    assert!(
        stdout.contains("duplicate: 1500000001 x2 (Skin/SkinName, Standard/GUID)"),
        "{stdout}"
    );
    assert!(
        stdout.contains("range: 1010017 (below_base) — Standard/InfoDescription"),
        "{stdout}"
    );

    // --mods-dir alias with no cache: seeded registry and GUIDCHECK match.
    let report = json_stdout(&run_ok(&[
        "features",
        "guid-check",
        "--mods-dir",
        s(&mods),
        "--guid",
        "1500000002",
        "--json",
    ]));
    assert_eq!(report["used"]["source"], "seeded");
    assert_eq!(report["used"]["cache"], Value::Null);
    assert_eq!(report["used"]["total"], 19);
    assert_eq!(report["used"]["collisions"], serde_json::json!([]));
    assert_eq!(
        report["mods"][0]["guidcheck"]["matches"],
        serde_json::json!([{"guid": 1_500_000_002u64, "mod_name": "ModB"}])
    );
    assert_eq!(report["files"], serde_json::json!([]));

    // Errors and validation.
    let stderr = run_err(&["features", "guid-check"]);
    assert!(stderr.contains("at least one PATH"), "{stderr}");
    let stderr = run_err(&["features", "guid-check", s(&temp.path().join("missing"))]);
    assert!(stderr.contains("path not found"), "{stderr}");
    let bad_ext = temp.path().join("notes.bin");
    write_file(&bad_ext, "x");
    let stderr = run_err(&["features", "guid-check", s(&bad_ext)]);
    assert!(stderr.contains("unsupported input file"), "{stderr}");
    let stderr = run_err(&["features", "guid-check", s(&mods), "--guid", "not-a-guid"]);
    assert!(stderr.contains("invalid --guid"), "{stderr}");
    let stderr = run_err(&["features", "guid-check", s(&mods), "--base-guid", "0"]);
    assert!(stderr.contains("--base-guid"), "{stderr}");
    let stderr = run_err(&[
        "features",
        "guid-check",
        "--mods-dir",
        s(&mods),
        "--cache",
        s(&temp.path().join("missing.cache")),
    ]);
    assert!(stderr.contains("cache file not found"), "{stderr}");
    let stderr = run_err(&[
        "features",
        "guid-check",
        s(&mods),
        "--docklands-texts",
        s(&temp.path().join("missing.xml")),
    ]);
    assert!(
        stderr.contains("docklands texts file not found"),
        "{stderr}"
    );
    let not_dir = temp.path().join("file-as-root.txt");
    write_file(&not_dir, "1\r\n");
    let stderr = run_err(&["features", "guid-check", "--mods-dir", s(&not_dir)]);
    assert!(
        stderr.contains("mods folder is not a directory"),
        "{stderr}"
    );
    let malformed = temp.path().join("bad.xml");
    write_file(&malformed, "<!DOCTYPE Assets><Assets></Assets>");
    let stderr = run_err(&["features", "guid-check", s(&malformed)]);
    assert!(stderr.contains("cannot parse XML"), "{stderr}");
}

#[test]
fn guid_release_preview_reports_released_and_added_guids() {
    let temp = tempdir().unwrap();
    let xml_dir = temp.path().join("_tAll");
    fs::create_dir_all(&xml_dir).unwrap();
    let wrapper = |guid: &str, info: &str| -> String {
        format!(
            "<ModOps><ModOp Type=\"replace\" GUID=\"{guid}\"><Asset><Template>Product</Template><Values><Standard><GUID>{guid}</GUID><InfoDescription>{info}</InfoDescription></Standard></Values></Asset></ModOp></ModOps>"
        )
    };
    write_file(
        &xml_dir.join("1500000001 [ModA_MOD].xml"),
        wrapper("1500000001", "1010017"),
    );
    // Ignored: not a *_MOD].xml name, and hidden names are skipped.
    write_file(&xml_dir.join("notes.xml"), wrapper("1500000099", "1010017"));
    write_file(
        &xml_dir.join(".1500000010_MOD].xml"),
        wrapper("1500000010", "1010017"),
    );

    let game_mods = temp.path().join("game-mods");
    write_file(
        &game_mods.join("ModGame/data/config/export/main/asset/assets.xml"),
        "<ModOps><ModOp Type=\"replace\" GUID=\"1500000002\"><Asset><Template>Product</Template><Values><Standard><GUID>1500000002</GUID></Standard></Values><Skin><SkinName>1500000005</SkinName></Skin></Asset></ModOp></ModOps>",
    );
    let target_mods = temp.path().join("new_mods");
    write_file(
        &target_mods.join("_ModTarget/data/config/export/main/asset/assets.xml"),
        wrapper("1500000003", "1010017"),
    );

    let cache = temp.path().join("guids.cache");
    write_file(
        &cache,
        "1500000001\r\n1500000002\r\n1500000003\r\n1500000099\r\n1700009001\r\n",
    );
    let docklands = temp.path().join("texts_english.xml");
    write_file(
        &docklands,
        "<Texts><Text><GUID>1500000006</GUID><Text>Docklands</Text></Text></Texts>",
    );

    let args = [
        "features",
        "guid-release-preview",
        "--cache",
        s(&cache),
        "--modtool-xml-dir",
        s(&xml_dir),
        "--game-mods-dir",
        s(&game_mods),
        "--target-mods-dir",
        s(&target_mods),
        "--target-prefix",
        "_",
        "--docklands-texts",
        s(&docklands),
    ];
    let mut json_args = args.to_vec();
    json_args.push("--json");
    let report = json_stdout(&run_ok(&json_args));
    assert_eq!(report["dry_run"], true);
    assert_eq!(report["written"], false);
    assert_eq!(report["cache"].as_str().unwrap(), s(&cache));
    assert_eq!(report["base_guid"], 1_400_000_000u64);
    assert_eq!(report["max_guid"], 4_294_967_295u64);
    assert_eq!(report["previous"]["source"], "cache");
    assert_eq!(report["previous"]["cache_entries"], 5);
    assert_eq!(report["previous"]["reserved"], 19);
    assert_eq!(report["previous"]["docklands_guids"], 1);
    assert_eq!(report["previous"]["skipped_cache_lines"], 0);
    assert_eq!(report["previous"]["total"], 24);
    assert_eq!(
        report["roots"]["modtool_xml_dir"].as_str().unwrap(),
        s(&xml_dir)
    );
    assert_eq!(
        report["roots"]["game_mods_dir"].as_str().unwrap(),
        s(&game_mods)
    );
    assert_eq!(
        report["roots"]["target_mods_dir"].as_str().unwrap(),
        s(&target_mods)
    );
    assert_eq!(report["roots"]["target_prefix"], "_");
    assert_eq!(
        report["roots"]["docklands_texts"].as_str().unwrap(),
        s(&docklands)
    );
    assert_eq!(report["scanned_files"], 3);
    assert_eq!(report["released_count"], 1);
    assert_eq!(report["released"], serde_json::json!([1_500_000_099u64]));
    assert_eq!(report["added_count"], 1);
    assert_eq!(report["added"], serde_json::json!([1_500_000_005u64]));
    assert_eq!(report["rebuilt_total"], 24);
    assert_eq!(report["warnings"], serde_json::json!([]));

    // Text output.
    let output = run_ok(&args);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("guid-release-preview: dry run — nothing written"),
        "{stdout}"
    );
    assert!(stdout.contains("previous total 24)"), "{stdout}");
    assert!(stdout.contains("scanned files: 3"), "{stdout}");
    assert!(stdout.contains("released (1): 1500000099"), "{stdout}");
    assert!(stdout.contains("added (1): 1500000005"), "{stdout}");
    assert!(stdout.contains("rebuilt total: 24"), "{stdout}");

    // Errors and validation.
    let stderr = run_err(&["features", "guid-release-preview"]);
    assert!(stderr.contains("--cache"), "{stderr}");
    let stderr = run_err(&["features", "guid-release-preview", "--cache", s(&cache)]);
    assert!(
        stderr.contains("at least one of --modtool-xml-dir"),
        "{stderr}"
    );
    let stderr = run_err(&[
        "features",
        "guid-release-preview",
        "--cache",
        s(&temp.path().join("missing.cache")),
        "--modtool-xml-dir",
        s(&xml_dir),
    ]);
    assert!(stderr.contains("cache file not found"), "{stderr}");
    let stderr = run_err(&[
        "features",
        "guid-release-preview",
        "--cache",
        s(&cache),
        "--game-mods-dir",
        s(&temp.path().join("missing-mods")),
    ]);
    assert!(
        stderr.contains("game mods folder is not a directory"),
        "{stderr}"
    );
    let stderr = run_err(&[
        "features",
        "guid-release-preview",
        "--cache",
        s(&cache),
        "--modtool-xml-dir",
        s(&xml_dir),
        "--base-guid",
        "0",
    ]);
    assert!(stderr.contains("--base-guid"), "{stderr}");
    let stderr = run_err(&[
        "features",
        "guid-release-preview",
        "--cache",
        s(&cache),
        "--modtool-xml-dir",
        s(&xml_dir),
        "--docklands-texts",
        s(&temp.path().join("missing.xml")),
    ]);
    assert!(
        stderr.contains("docklands texts file not found"),
        "{stderr}"
    );
}
