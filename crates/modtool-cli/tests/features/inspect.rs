use super::*;

#[test]
fn features_help_and_doctor_advertise_the_new_commands() {
    let output = run_ok(&["features", "--help"]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    for command in [
        "split-assets",
        "export-templates",
        "mods-list",
        "settings-show",
        "history-parse",
        "assets-origin",
        "buildmenu-using",
        "buildmenu-prodchain",
        "translation-create",
        "translation-rows",
        "guid-scan",
        "triggers-render",
        "guid-check",
        "costs",
        "guid-release-preview",
        "translation-reset",
        "translation-refresh",
        "regions-show",
        "pop-max-res",
        "mods-anno",
    ] {
        assert!(
            stdout.contains(command),
            "missing {command} in help: {stdout}"
        );
    }
    assert!(
        stdout.contains("tools from the CLI:")
            && stdout.contains("export/icon helpers")
            && stdout.contains("history/buildmenu/translation/GUID/trigger/cost inspection")
            && stdout.contains("settings/mod listing"),
        "stale features about text: {stdout}"
    );
    let output = run_ok(&["doctor", "--json"]);
    let report = json_stdout(&output);
    for flag in [
        "split_assets",
        "export_templates",
        "mods_list",
        "settings_show",
        "history_parse",
        "assets_origin",
        "buildmenu_using",
        "buildmenu_prodchain",
        "translation_create",
        "translation_rows",
        "guid_scan",
        "triggers_render",
        "guid_check",
        "costs",
        "guid_release_preview",
        "translation_reset",
    ] {
        assert_eq!(
            report["capabilities"]["features_cli"][flag], true,
            "missing doctor flag {flag}: {report}"
        );
    }
    let output = run_ok(&["doctor"]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Features CLI:"), "{stdout}");
    assert!(stdout.contains("split-assets"), "{stdout}");
    assert!(stdout.contains("triggers-render"), "{stdout}");
    assert!(stdout.contains("guid-check"), "{stdout}");
    assert!(stdout.contains("costs"), "{stdout}");
    assert!(stdout.contains("guid-release-preview"), "{stdout}");
    assert!(stdout.contains("translation-reset"), "{stdout}");
}

#[test]
fn history_parse_and_assets_origin_report_workspace_and_origin() {
    let temp = tempdir().unwrap();
    let ws = temp.path().join("plan.wsp");
    write_file(
        &ws,
        "[history]\r\n15000000\r\nnot-a-guid\r\n15000000\r\n1010052\r\n[other]\r\n1400000001\r\n",
    );
    let output = run_ok(&["features", "history-parse", s(&ws), "--json"]);
    let report = json_stdout(&output);
    assert_eq!(report["file"].as_str().unwrap(), s(&ws));
    assert_eq!(report["capacity"], 640);
    assert_eq!(report["history_max"], 640);
    assert_eq!(report["section_found"], true);
    assert_eq!(report["count"], 2);
    assert_eq!(
        report["entries"],
        serde_json::json!(["15000000", "1010052"])
    );
    assert_eq!(report["skipped_invalid"], 1);
    assert_eq!(report["skipped_duplicate"], 1);
    assert_eq!(report["truncated"], 0);

    // Capacity truncation.
    let big = temp.path().join("big.wsp");
    let mut text = String::from("[history]\r\n");
    for index in 1..=5 {
        text.push_str(&format!("{index}\r\n"));
    }
    write_file(&big, text);
    let output = run_ok(&[
        "features",
        "history-parse",
        s(&big),
        "--capacity",
        "2",
        "--json",
    ]);
    let report = json_stdout(&output);
    assert_eq!(report["capacity"], 2);
    assert_eq!(report["entries"], serde_json::json!(["1", "2"]));
    assert_eq!(report["truncated"], 3);

    // Missing [history] section is reported, not an error.
    let no_section = temp.path().join("nosection.wsp");
    write_file(&no_section, "[other]\r\n1\r\n");
    let output = run_ok(&["features", "history-parse", s(&no_section), "--json"]);
    let report = json_stdout(&output);
    assert_eq!(report["section_found"], false);
    assert_eq!(report["count"], 0);

    // Text output.
    let output = run_ok(&["features", "history-parse", s(&ws)]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("history-parse: 2 entries"), "{stdout}");
    assert!(stdout.contains("entries: 15000000 1010052"), "{stdout}");

    // Errors.
    let stderr = run_err(&[
        "features",
        "history-parse",
        s(&temp.path().join("missing.wsp")),
    ]);
    assert!(stderr.contains("workspace file not found"), "{stderr}");
    let stderr = run_err(&["features", "history-parse", s(&ws), "--capacity", "0"]);
    assert!(stderr.contains("--capacity"), "{stderr}");

    // ASSETTYPE / asset_origin classification.
    let origin = |args: &[&str]| -> Value {
        let mut full = vec!["features", "assets-origin"];
        full.extend_from_slice(args);
        json_stdout(&run_ok(&full))
    };
    let plain = origin(&["--guid", "15000000", "--json"]);
    assert_eq!(plain["guid"], "15000000");
    assert_eq!(plain["origin"], "original");
    assert_eq!(plain["asset_type"], 0);
    assert_eq!(plain["legend_label"], "Original object");
    assert_eq!(plain["is_mod_file"], false);
    assert_eq!(plain["guid_range_low"], 1_400_000_000u64);
    let edited = origin(&["--guid", "15000000", "--mod-file", "--json"]);
    assert_eq!(edited["origin"], "edited");
    assert_eq!(edited["asset_type"], 1);
    assert_eq!(edited["legend_label"], "Edited object");
    let created = origin(&["--guid", "1400000001", "--json"]);
    assert_eq!(created["origin"], "created");
    assert_eq!(created["asset_type"], 2);
    assert_eq!(created["legend_label"], "Created object");
    let created_mod = origin(&["--guid", "1400000001", "--mod-file", "--json"]);
    assert_eq!(created_mod["origin"], "created");
    let output = run_ok(&[
        "features",
        "assets-origin",
        "--guid",
        "15000000",
        "--mod-file",
    ]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Edited object"), "{stdout}");
}

#[test]
fn buildmenu_using_and_prodchain_inspect_wrappers() {
    let temp = tempdir().unwrap();
    let app = temp.path().join("app");
    let editor_files = app.join("EditorFiles");
    write_file(
        &editor_files.join("_lMenuAll/xml.list"),
        "9001 [TestMenu].xml\n9002 [OtherMenu].xml\n",
    );
    // Menu 9001 lists chain 112709 and building 2000000201 directly.
    write_file(
        &editor_files.join("_lGlobalBuildMenu/all/9001 [TestMenu].xml"),
        r#"<ModOps><ModOp Type="replace" GUID="9001"><Asset><Template>ConstructionCategory</Template><Values><Standard><GUID>9001</GUID></Standard><ConstructionCategory><BuildingList><Item><Building>112709</Building></Item><Item><Building>2000000201</Building></Item></BuildingList></ConstructionCategory></Values></Asset></ModOp></ModOps>"#,
    );
    // Menu 9002 is unrelated.
    write_file(
        &editor_files.join("_lGlobalBuildMenu/all/9002 [OtherMenu].xml"),
        r#"<ModOps><ModOp Type="replace" GUID="9002"><Asset><Template>ConstructionCategory</Template><Values><Standard><GUID>9002</GUID></Standard><ConstructionCategory><BuildingList><Item><Building>2000000301</Building></Item></BuildingList></ConstructionCategory></Values></Asset></ModOp></ModOps>"#,
    );
    // Binary chain 112709 with output building 2000000001.
    write_file(
        &editor_files.join("ProductionChain/112709 [Bretter].xml"),
        r#"<ModOps><ModOp Type="replace" GUID="112709"><Asset><Template>ProductionChain</Template><Values><Standard><GUID>112709</GUID></Standard><ProductionChain><Building>2000000001</Building><Tier1><Item><Building>2000000011</Building><Tier2><Item><Building>2000000021</Building><Tier3><Item><Building>2000000031</Building></Item></Tier3></Item><Item><Building>2000000022</Building></Item></Tier2></Item><Item><Building>2000000012</Building></Item></Tier1></ProductionChain></Values></Asset></ModOp></ModOps>"#,
    );
    // Ternary chain 112710 (3 Tier1 items).
    write_file(
        &editor_files.join("ProductionChain/112710 [Pemmikan].xml"),
        r#"<ModOps><ModOp Type="replace" GUID="112710"><Asset><Template>ProductionChain</Template><Values><Standard><GUID>112710</GUID></Standard><ProductionChain><Building>2000000101</Building><Tier1><Item><Building>2000000111</Building></Item><Item><Building>2000000112</Building></Item><Item><Building>2000000113</Building></Item></Tier1></ProductionChain></Values></Asset></ModOp></ModOps>"#,
    );

    // GETPRODCHAIN finds chain 112709 as the output chain of building 2000000001,
    // and MENUSUSING then matches menu 9001 (its BuildingList lists the chain).
    let output = run_ok(&[
        "features",
        "buildmenu-using",
        "2000000001",
        "--app-dir",
        s(&app),
        "--json",
    ]);
    let report = json_stdout(&output);
    assert_eq!(report["guid"], "2000000001");
    assert_eq!(report["menu_list_exists"], true);
    assert_eq!(report["chains"], serde_json::json!(["112709"]));
    assert_eq!(report["menus"], serde_json::json!(["9001"]));

    // A chain GUID listed directly in a menu also matches.
    let output = run_ok(&[
        "features",
        "buildmenu-using",
        "112709",
        "--app-dir",
        s(&app),
        "--json",
    ]);
    let report = json_stdout(&output);
    assert_eq!(report["menus"], serde_json::json!(["9001"]));

    // Unused GUID: no menus or chains.
    let output = run_ok(&[
        "features",
        "buildmenu-using",
        "2000000301",
        "--app-dir",
        s(&app),
        "--json",
    ]);
    let report = json_stdout(&output);
    assert_eq!(report["menus"], serde_json::json!(["9002"]));
    assert_eq!(report["chains"], serde_json::json!([]));
    let output = run_ok(&[
        "features",
        "buildmenu-using",
        "999999999",
        "--app-dir",
        s(&app),
    ]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("0 menu(s), 0 production chain(s)"),
        "{stdout}"
    );

    // NEWPRODCHAIN_LOAD + GETPRODCHAINMODE: binary chain.
    let output = run_ok(&[
        "features",
        "buildmenu-prodchain",
        "112709",
        "--app-dir",
        s(&app),
        "--json",
    ]);
    let report = json_stdout(&output);
    assert_eq!(report["guid"], "112709");
    assert_eq!(report["loaded_guid"], "112709");
    assert_eq!(report["mode"], "binary");
    assert_eq!(report["detected_mode"], "binary");
    assert_eq!(report["tier0"], "2000000001");
    assert_eq!(
        report["tier1"],
        serde_json::json!(["2000000011", "2000000012"])
    );
    assert_eq!(
        report["tier2"],
        serde_json::json!(["2000000021", "2000000022", "", ""])
    );
    let tier3 = report["tier3"].as_array().unwrap();
    assert_eq!(tier3.len(), 8);
    assert_eq!(tier3[0], "2000000031");
    assert!(tier3[1..].iter().all(|value| value == ""));

    // Ternary chain: 3 tier-1 slots, 6 tier-2 slots, no tier-3.
    let output = run_ok(&[
        "features",
        "buildmenu-prodchain",
        "112710",
        "--app-dir",
        s(&app),
        "--json",
    ]);
    let report = json_stdout(&output);
    assert_eq!(report["mode"], "ternary");
    assert_eq!(report["detected_mode"], "ternary");
    assert_eq!(
        report["tier1"],
        serde_json::json!(["2000000111", "2000000112", "2000000113"])
    );
    assert_eq!(report["tier2"].as_array().unwrap().len(), 6);
    assert!(report["tier3"].as_array().unwrap().is_empty());

    // Text mode.
    let output = run_ok(&[
        "features",
        "buildmenu-prodchain",
        "112709",
        "--app-dir",
        s(&app),
    ]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("buildmenu-prodchain: 112709 — binary mode"),
        "{stdout}"
    );
    assert!(stdout.contains("tier1 (2 slot(s), 2 filled)"), "{stdout}");

    // Unknown chain wrapper: loaded_guid null, no error.
    let output = run_ok(&[
        "features",
        "buildmenu-prodchain",
        "999",
        "--app-dir",
        s(&app),
        "--json",
    ]);
    let report = json_stdout(&output);
    assert_eq!(report["loaded_guid"], Value::Null);
    assert_eq!(report["tier1"], serde_json::json!(["", ""]));
    let output = run_ok(&[
        "features",
        "buildmenu-prodchain",
        "999",
        "--app-dir",
        s(&app),
    ]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("no wrapper found"), "{stdout}");

    // Errors.
    let stderr = run_err(&[
        "features",
        "buildmenu-using",
        "112709",
        "--app-dir",
        s(&temp.path().join("missing-app")),
    ]);
    assert!(stderr.contains("app folder not found"), "{stderr}");
    let empty_app = temp.path().join("empty-app");
    fs::create_dir_all(&empty_app).unwrap();
    let stderr = run_err(&[
        "features",
        "buildmenu-prodchain",
        "112709",
        "--app-dir",
        s(&empty_app),
    ]);
    assert!(stderr.contains("EditorFiles folder not found"), "{stderr}");
}
