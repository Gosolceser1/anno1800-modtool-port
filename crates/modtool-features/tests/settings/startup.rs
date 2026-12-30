use super::*;

// ---------------------------------------------------------------------------
// F44 / _STARTUP maintenance orchestration: UNDERSCOREMODS,
// RELEASEUNUSEDGUIDS, CREATETEMPMENU
// ---------------------------------------------------------------------------

/// A structural fake of the read-only shipped distribution tree
/// (`<root>/ModTool_5.5/ModTool/res`) used to verify the write guard.
fn fake_shipped_tree(root: &Path) -> PathBuf {
    let shipped = root.join("ModTool_5.5");
    write_file(&shipped.join("ModTool/res/marker.txt"), b"keep");
    shipped
}

#[test]
fn underscore_mods_helper_renames_game_and_new_mods_and_refuses_shipped_tree() {
    let temp = scratch();
    let app = temp.path().join("app");
    let game = game_dir(temp.path());
    let game_mods = game.join("mods");

    // Tagged mods in `<game>/mods`: Product → `_`, MOD package → `__`,
    // passive `-` mod → `-_`; hidden folders and folders without a tag are
    // reported, not renamed.
    write_file(
        &game_mods.join("MyMod/modtool.tag"),
        "[ModTool]\r\nProduct\r\n",
    );
    write_file(
        &game_mods.join("-Passive/modtool.tag"),
        "[ModTool]\r\nProduct\r\n",
    );
    write_file(
        &game_mods.join("Pkg [Package]/modtool.tag"),
        "[ModTool]\r\nMOD package\r\n",
    );
    write_file(
        &game_mods.join(".hidden/modtool.tag"),
        "[ModTool]\r\nProduct\r\n",
    );
    fs::create_dir_all(game_mods.join("NoTag")).unwrap();
    // Tagged mods in `<app>/new_mods` (`$GGTARGET`): `_NewMod` already has
    // the target name, `Other`/`Pkg2` are renamed.
    write_file(
        &app.join("new_mods/_NewMod/modtool.tag"),
        "[ModTool]\r\nProduct\r\n",
    );
    write_file(
        &app.join("new_mods/Other/modtool.tag"),
        "[ModTool]\r\nProduct\r\n",
    );
    write_file(
        &app.join("new_mods/Pkg2/modtool.tag"),
        "[ModTool]\r\nMOD package\r\n",
    );

    // Mode 1 (`$G_MODTOOL_FIRST = 1`): prefix everything tagged.
    let outcome = execute_underscore_mods(&app, &game, true).expect("underscore mode 1");
    assert!(outcome.modtool_first);
    assert_eq!(outcome.game_mods_dir, game_mods);
    assert_eq!(outcome.new_mods_dir, app.join("new_mods"));
    let mut renamed: Vec<(String, String)> = outcome
        .report
        .renamed
        .iter()
        .map(|rename| (rename.from.clone(), rename.to.clone()))
        .collect();
    renamed.sort();
    let mut expected = vec![
        ("-Passive".to_owned(), "-_Passive".to_owned()),
        ("MyMod".to_owned(), "_MyMod".to_owned()),
        ("Other".to_owned(), "_Other".to_owned()),
        ("Pkg [Package]".to_owned(), "__Pkg [Package]".to_owned()),
        ("Pkg2".to_owned(), "__Pkg2".to_owned()),
    ];
    expected.sort();
    assert_eq!(renamed, expected);
    assert!(outcome.report.unchanged.contains(&"_NewMod".to_owned()));
    assert!(outcome.report.hidden.contains(&".hidden".to_owned()));
    assert!(outcome.report.without_tag.contains(&"NoTag".to_owned()));
    assert!(outcome.report.conflicts.is_empty());
    assert!(outcome.report.rejected.is_empty());
    assert!(game_mods.join("_MyMod/modtool.tag").is_file());
    assert!(game_mods.join("-_Passive/modtool.tag").is_file());
    assert!(game_mods.join("__Pkg [Package]/modtool.tag").is_file());
    assert!(!game_mods.join("MyMod").exists());
    assert!(!game_mods.join("-Passive").exists());
    assert!(game_mods.join(".hidden/modtool.tag").is_file());
    assert!(game_mods.join("NoTag").is_dir());
    assert!(app.join("new_mods/_Other/modtool.tag").is_file());
    assert!(app.join("new_mods/__Pkg2/modtool.tag").is_file());
    assert!(app.join("new_mods/_NewMod/modtool.tag").is_file());

    // Mode 0: strip the prefixes again (all tagged folders).
    let outcome = execute_underscore_mods(&app, &game, false).expect("underscore mode 0");
    assert!(!outcome.modtool_first);
    let mut renamed: Vec<(String, String)> = outcome
        .report
        .renamed
        .iter()
        .map(|rename| (rename.from.clone(), rename.to.clone()))
        .collect();
    renamed.sort();
    let mut expected = vec![
        ("-_Passive".to_owned(), "-Passive".to_owned()),
        ("_MyMod".to_owned(), "MyMod".to_owned()),
        ("_NewMod".to_owned(), "NewMod".to_owned()),
        ("_Other".to_owned(), "Other".to_owned()),
        ("__Pkg [Package]".to_owned(), "Pkg [Package]".to_owned()),
        ("__Pkg2".to_owned(), "Pkg2".to_owned()),
    ];
    expected.sort();
    assert_eq!(renamed, expected);
    assert!(game_mods.join("MyMod/modtool.tag").is_file());
    assert!(game_mods.join("-Passive/modtool.tag").is_file());
    assert!(game_mods.join("Pkg [Package]/modtool.tag").is_file());
    assert!(app.join("new_mods/Other/modtool.tag").is_file());
    assert!(app.join("new_mods/Pkg2/modtool.tag").is_file());
    assert!(app.join("new_mods/NewMod/modtool.tag").is_file());
    assert!(!game_mods.join("_MyMod").exists());

    // A folder without `modtool.tag` is never renamed, even with `_`.
    write_file(&game_mods.join("_untagged/readme.txt"), b"x");
    let outcome = execute_underscore_mods(&app, &game, false).expect("untagged");
    assert!(!outcome.report.renamed.iter().any(|r| r.from == "_untagged"));
    assert!(game_mods.join("_untagged").is_dir());

    // The read-only shipped distribution tree is refused for app and game
    // roots and stays byte-identical.
    let shipped = fake_shipped_tree(temp.path());
    assert!(path_in_shipped_distribution(&shipped));
    assert!(path_in_shipped_distribution(
        &shipped.join("ModTool/res/marker.txt")
    ));
    assert!(!path_in_shipped_distribution(&app));
    assert!(!path_in_shipped_distribution(&game));
    let marker = shipped.join("ModTool/res/marker.txt");
    let error = execute_underscore_mods(&shipped, &game, true).unwrap_err();
    assert!(matches!(error, SettingsError::ShippedTree(_)), "{error}");
    let error = execute_underscore_mods(&app, &shipped, true).unwrap_err();
    assert!(matches!(error, SettingsError::ShippedTree(_)), "{error}");
    assert_eq!(fs::read(&marker).unwrap(), b"keep");
    if let Some(real) = distribution_modtool_dir() {
        assert!(path_in_shipped_distribution(&real));
        let error = execute_underscore_mods(&real, &game, true).unwrap_err();
        assert!(matches!(error, SettingsError::ShippedTree(_)), "{error}");
    }
}

#[test]
fn release_unused_guids_helper_rewrites_cache_and_reports_released() {
    let temp = scratch();
    let app = temp.path().join("app");
    let game = game_dir(temp.path());
    let lang = game_language("english");

    // (1) EditorFiles\_tAll\*_MOD].xml: Standard/GUID, InfoDescription,
    // Skin/SkinName and Skin/SkinDescription are all collected
    // (RELEASEUNUSEDGUIDS_XMLGET, 47921–47947).
    write_file(
        &app.join("EditorFiles/_tAll/1500000001 [Thing_MOD].xml"),
        "<ModOps><Asset><Values><Standard><GUID>1500000001</GUID><InfoDescription>1500000002</InfoDescription></Standard><Skin><SkinName>1500000003</SkinName><SkinDescription>1500000004</SkinDescription></Skin></Values></Asset></ModOps>",
    );
    write_file(&app.join("EditorFiles/_tAll/readme.txt"), "ignored");
    // (2) <game>/mods/<mod>/.../assets.xml (ModOps asset XML): Standard GUID
    // and InfoDescription (ModOp/@GUID attributes are not collected by
    // RELEASEUNUSEDGUIDS_XMLGET and stay ignored).
    write_file(
        &game.join("mods/_GameMod/data/config/export/main/asset/assets.xml"),
        "<ModOps><ModOp Type=\"replace\" GUID=\"1500000098\"><Asset><Values><Standard><GUID>1500000006</GUID><InfoDescription>1500000005</InfoDescription></Standard></Values></Asset></ModOp></ModOps>",
    );
    // (3) <app>/new_mods/<mod>/.../assets.xml (`_` target prefix resolved).
    write_file(
        &app.join("new_mods/_TargetMod/data/config/export/main/asset/assets.xml"),
        "<ModOps><ModOp Type=\"replace\" GUID=\"1500000007\"><Asset><Values><Standard><GUID>1500000007</GUID></Standard></Values></Asset></ModOp></ModOps>",
    );
    // Docklands texts GUIDs are preserved (GETUSEDGUIDS 57449–57458).
    write_file(
        &app.join("Temp/Docklands/data/config/gui/texts_english.xml"),
        "<TextExport><Texts><Text><GUID>1500000010</GUID><Text>Dock</Text></Text></Texts></TextExport>",
    );
    // Previous used-GUID cache: two live entries, one stale entry that must
    // be released, and one catalogue GUID below the mod range.
    write_file(
        &app.join("Temp/guids.cache"),
        "500\r\n1500000001\r\n1500000099\r\n",
    );

    let outcome = execute_release_unused_guids(&app, &game, true, &lang).expect("release");
    assert_eq!(outcome.released, vec![1_500_000_099]);
    assert_eq!(outcome.released_count(), 1);
    assert_eq!(
        outcome.added,
        vec![
            1_500_000_002,
            1_500_000_003,
            1_500_000_004,
            1_500_000_005,
            1_500_000_006,
            1_500_000_007,
        ]
    );
    assert_eq!(outcome.scanned_files, 3);
    assert!(outcome.warnings.is_empty(), "{:?}", outcome.warnings);
    assert_eq!(outcome.cache_path, app.join("Temp/guids.cache"));
    assert!(outcome.registry.contains(Guid::new(1_500_000_001)));
    assert!(!outcome.registry.contains(Guid::new(1_500_000_099)));
    assert!(outcome.registry.contains(Guid::new(1_500_000_010)));
    assert!(
        outcome.registry.contains(Guid::new(500)),
        "non-mod catalogue GUIDs stay in the registry"
    );
    for reserved in [
        1_700_009_001u32,
        1_700_009_002,
        2_000_006_000,
        1_620_000_100,
    ] {
        assert!(
            outcome.registry.contains(Guid::new(reserved)),
            "reserved GUID {reserved} preserved"
        );
    }
    // The rebuilt list is persisted atomically to Temp\guids.cache: mod-range
    // entries only (>= $G_BASEGUIDLOWEST), stale GUID removed, new GUIDs and
    // reservations/Docklands included.
    let cache_text = fs::read_to_string(&outcome.cache_path).unwrap();
    let cache = GuidCache::from_text(&cache_text);
    assert_eq!(cache_text, cache.to_text(), "cache is saved sorted CRLF");
    for used in [
        1_500_000_001u32,
        1_500_000_002,
        1_500_000_003,
        1_500_000_004,
        1_500_000_005,
        1_500_000_006,
        1_500_000_007,
        1_500_000_010,
        1_700_009_001,
    ] {
        assert!(cache.contains(used), "cache should contain {used}");
    }
    assert!(!cache.contains(1_500_000_099));
    assert!(!cache.contains(500));
    assert_eq!(outcome.cache_entries, cache.len());
    // The scan itself never rewrites the scanned XML files.
    assert!(
        fs::read_to_string(
            app.join("new_mods/_TargetMod/data/config/export/main/asset/assets.xml")
        )
        .unwrap()
        .contains("1500000007")
    );

    // Read-only scan: a second run with the rebuilt cache releases nothing.
    let again = execute_release_unused_guids(&app, &game, true, &lang).expect("second release");
    assert!(again.released.is_empty());
    assert_eq!(again.released_count(), 0);
    assert!(again.added.is_empty());

    // A missing cache still seeds reservations + Docklands texts and creates
    // Temp\guids.cache; unreadable target mods only produce warnings.
    let temp2 = scratch();
    let app2 = temp2.path().join("app");
    let game2 = game_dir(temp2.path());
    write_file(
        &game2.join("mods/Broken/data/config/export/main/asset/assets.xml"),
        "<ModOps><ModOp>",
    );
    let outcome = execute_release_unused_guids(&app2, &game2, false, &lang).expect("fresh");
    assert!(outcome.released.is_empty());
    assert!(outcome.cache_path.is_file());
    assert!(outcome.cache_entries > 0);
    assert!(
        outcome
            .warnings
            .iter()
            .any(|warning| warning.contains("Broken") || warning.contains("XML")),
        "{:?}",
        outcome.warnings
    );

    // Shipped tree roots are refused and untouched.
    let shipped = fake_shipped_tree(temp2.path());
    let error = execute_release_unused_guids(&shipped, &game2, true, &lang).unwrap_err();
    assert!(matches!(error, SettingsError::ShippedTree(_)), "{error}");
    let error = execute_release_unused_guids(&app2, &shipped, true, &lang).unwrap_err();
    assert!(matches!(error, SettingsError::ShippedTree(_)), "{error}");
    assert_eq!(
        fs::read(shipped.join("ModTool/res/marker.txt")).unwrap(),
        b"keep"
    );
    assert_eq!(GUID_RELEASED_SUFFIX, " GUIDs released.");
}
