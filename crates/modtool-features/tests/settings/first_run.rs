use super::*;

// ---------------------------------------------------------------------------
// Game language resolution and fallback
// ---------------------------------------------------------------------------

#[test]
fn configured_game_language_is_never_overwritten_by_a_missing_texts_file() {
    let temp = scratch();
    let app = temp.path().join("app");
    write_file(&app.join("AssetEditor.ini"), "lang=french\nlang_gui=2\n");
    write_file(
        &app.join("source_xml").join("texts_english.xml"),
        "<TextExport/>",
    );

    let load = Settings::load(&app).expect("load");
    assert_eq!(load.settings.game_language.as_str(), "french");
    assert_eq!(load.settings.language, Language::French);
    assert!(load.report.game_texts_missing);
    assert!(
        load.report
            .warnings
            .iter()
            .any(|warning| warning.contains("falls back to English"))
    );
    // Effective language falls back to English (matching translation.rs),
    // but the configured value is preserved for later saves.
    assert_eq!(
        load.settings.effective_game_language(&app).as_str(),
        "english"
    );
    let mut settings = load.settings;
    settings.save(&app).expect("save");
    assert!(
        fs::read_to_string(app.join("AssetEditor.ini"))
            .unwrap()
            .contains("lang=french\r\n")
    );

    // Once the French text file exists, the configured language is effective.
    write_file(
        &app.join("source_xml").join("texts_french.xml"),
        "<TextExport/>",
    );
    let load = Settings::load(&app).expect("reload");
    assert!(!load.report.game_texts_missing);
    assert_eq!(
        load.settings.effective_game_language(&app).as_str(),
        "french"
    );
    assert!(
        load.report.warnings.is_empty(),
        "{:?}",
        load.report.warnings
    );
}

#[test]
fn game_text_fallback_uses_explicit_directory_helper() {
    let temp = scratch();
    let texts = temp.path().join("source_xml");
    write_file(&texts.join("texts_english.xml"), "<TextExport/>");
    let mut settings = Settings {
        game_language: game_language("german"),
        ..Settings::default()
    };
    // No texts_german.xml: fallback is English, never German (the old bug).
    assert_eq!(
        settings.effective_game_language_from(&texts).as_str(),
        "english"
    );
    write_file(&texts.join("texts_german.xml"), "<TextExport/>");
    assert_eq!(
        settings.effective_game_language_from(&texts).as_str(),
        "german"
    );
    // A configured custom language is normalised and accepted when present.
    settings.game_language = game_language("Brazilian");
    assert_eq!(settings.game_language.as_str(), "brazilian");
    assert_eq!(
        settings.effective_game_language_from(&texts).as_str(),
        "english"
    );
    write_file(&texts.join("texts_brazilian.xml"), "<TextExport/>");
    assert_eq!(
        settings.effective_game_language_from(&texts).as_str(),
        "brazilian"
    );
}

// ---------------------------------------------------------------------------
// Missing config and first-run detection
// ---------------------------------------------------------------------------

#[test]
fn missing_config_reports_first_run_defaults() {
    let temp = scratch();
    let app = temp.path().join("app");
    fs::create_dir_all(&app).unwrap();
    let load = Settings::load(&app).expect("load missing config");
    assert!(!load.report.existed);
    assert_eq!(load.report.path, app.join("AssetEditor.ini"));
    assert_eq!(load.report.encoding, TextEncoding::Windows1252);
    assert_eq!(load.report.bytes, 0);
    assert_eq!(load.report.keys_loaded, 0);
    assert!(load.report.warnings.is_empty());
    assert_eq!(load.settings, Settings::default());
    assert!(load.report.game_texts_missing);
    assert!(load.report.needs_setup(false));
    assert!(load.report.needs_setup(true));
    assert!(should_show_setup(false, false));
    assert!(should_show_setup(true, true));
    assert!(!should_show_setup(true, false));

    // Once a config exists the dialog only appears when Ctrl is held.
    load.settings.clone().save(&app).expect("save");
    let load = Settings::load(&app).expect("load existing config");
    assert!(load.report.existed);
    assert!(!load.report.needs_setup(false));
    assert!(load.report.needs_setup(true));
}

#[test]
fn atomic_save_leaves_no_temp_files_and_reports_io_errors() {
    let temp = scratch();
    let app = temp.path().join("nested").join("app");
    let mut settings = Settings::default();
    let outcome = settings.save(&app).expect("save into a new directory");
    assert_eq!(outcome.path, app.join("AssetEditor.ini"));
    assert!(outcome.path.is_file());
    let leftovers: Vec<_> = fs::read_dir(&app)
        .unwrap()
        .filter_map(Result::ok)
        .filter(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .starts_with(".AssetEditor.ini.")
        })
        .collect();
    assert!(leftovers.is_empty(), "temporary files must be renamed");

    // A directory at the target path produces a structured I/O error and
    // leaves no temporary file behind.
    let blocked = temp.path().join("blocked");
    fs::create_dir_all(blocked.join("AssetEditor.ini")).unwrap();
    let error = Settings::default()
        .save(&blocked)
        .expect_err("cannot replace a directory with a file");
    assert!(matches!(error, SettingsError::Io { .. }));
    let leftovers: Vec<_> = fs::read_dir(&blocked)
        .unwrap()
        .filter_map(Result::ok)
        .filter(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .starts_with(".AssetEditor.ini.")
        })
        .collect();
    assert!(leftovers.is_empty());
    assert!(blocked.join("AssetEditor.ini").is_dir());
    // Reading a directory as a config file is also a structured error.
    let error = Settings::load(&blocked).expect_err("config path is a directory");
    assert!(matches!(error, SettingsError::Io { .. }));
}

// ---------------------------------------------------------------------------
// LANGVALID / SELECTANNOPATH
// ---------------------------------------------------------------------------

#[test]
fn base_guid_validation_matches_langvalid_and_fixes_int_coercion() {
    let plain = validate_base_guid_input("1400000000");
    assert!(plain.valid);
    assert_eq!(plain.value, Some(1_400_000_000));
    assert_eq!(plain.normalized, "1400000000");
    assert!(!plain.truncated);
    assert_eq!(plain.error, None);

    let upper = validate_base_guid_input("2100000000");
    assert!(upper.valid);
    assert_eq!(upper.value, Some(2_100_000_000));

    // Legacy 10-character truncation, applied after trimming.
    let truncated = validate_base_guid_input("1400000123456");
    assert!(truncated.valid);
    assert!(truncated.truncated);
    assert_eq!(truncated.normalized, "1400000123");
    assert_eq!(truncated.value, Some(1_400_000_123));
    let spaces = validate_base_guid_input("  1400000000  ");
    assert!(spaces.valid);
    assert!(!spaces.truncated);
    assert_eq!(spaces.normalized, "1400000000");

    // Non-decimal 10-character input used to pass AutoIt's Int() coercion.
    let letters = validate_base_guid_input("14000abc00");
    assert!(!letters.valid);
    assert_eq!(letters.error, Some(BaseGuidInputError::NotDecimal));
    let overflow = validate_base_guid_input("99999999999");
    assert!(!overflow.valid);
    assert_eq!(overflow.error, Some(BaseGuidInputError::OutOfRange));

    let too_low = validate_base_guid_input("1399999999");
    assert!(!too_low.valid);
    assert_eq!(too_low.error, Some(BaseGuidInputError::OutOfRange));
    let too_high = validate_base_guid_input("2100000001");
    assert!(!too_high.valid);
    assert_eq!(too_high.error, Some(BaseGuidInputError::OutOfRange));
    let short = validate_base_guid_input("140000000");
    assert!(!short.valid);
    assert_eq!(short.error, Some(BaseGuidInputError::OutOfRange));
    let empty = validate_base_guid_input("   ");
    assert!(!empty.valid);
    assert_eq!(empty.error, Some(BaseGuidInputError::Empty));
    assert_eq!(empty.normalized, "");
}

#[test]
fn lang_valid_first_run_requires_both_game_folder_and_base_guid() {
    let temp = scratch();
    let game = game_dir(temp.path());
    assert!(is_valid_game_folder(&game));
    assert!(!is_valid_game_folder(&temp.path().join("not-a-game")));
    assert!(!is_valid_game_folder(Path::new("")));
    let empty = temp.path().join("empty");
    fs::create_dir_all(&empty).unwrap();
    assert!(!is_valid_game_folder(&empty));

    let valid = lang_valid_first_run(&game, "1400000000");
    assert!(valid.game_folder_ok);
    assert!(valid.base_guid.valid);
    assert!(valid.can_start);

    let truncated = lang_valid_first_run(&game, "1400000123456");
    assert!(truncated.can_start);
    assert!(truncated.base_guid.truncated);
    assert_eq!(truncated.base_guid.value, Some(1_400_000_123));

    let bad_path = lang_valid_first_run(&empty, "1400000000");
    assert!(!bad_path.game_folder_ok);
    assert!(!bad_path.can_start);

    let bad_guid = lang_valid_first_run(&game, "14000abc00");
    assert!(bad_guid.game_folder_ok);
    assert!(!bad_guid.base_guid.valid);
    assert!(!bad_guid.can_start);
    assert_eq!(
        bad_guid.base_guid.error,
        Some(BaseGuidInputError::NotDecimal)
    );
}

// ---------------------------------------------------------------------------
// First-run setup dialog state
// ---------------------------------------------------------------------------

#[test]
fn first_run_setup_uses_registry_default_then_applies_language_user_and_guid() {
    let temp = scratch();
    let game = game_dir(temp.path());
    let lookup = |key: &str, value: &str| -> Option<String> {
        assert_eq!(key, ANNO_REGISTRY_KEY);
        assert_eq!(value, ANNO_REGISTRY_VALUE);
        Some("D:/Games/Anno 1800".to_owned())
    };
    let no_env = |_: &str| -> Option<String> { None };

    let mut setup = FirstRunSetup::fresh(&lookup, &no_env);
    assert_eq!(setup.language, Language::German);
    assert_eq!(setup.game_language.as_str(), "german");
    assert_eq!(setup.game_path, PathBuf::from(r"D:\Games\Anno 1800"));
    assert_eq!(setup.user_name, DEFAULT_USER_NAME);
    assert_eq!(setup.base_guid_input, "1400000000");
    assert_eq!(setup.texture_quality, TextureQuality::Good);
    assert!(setup.replace_users_on_apply);
    // Registry path points at a non-existent folder, so Start is disabled.
    let validation = setup.validate();
    assert!(!validation.game_folder_ok);
    assert!(!validation.can_start);
    // Start is also rejected by `apply` in that state.
    assert!(matches!(
        setup.apply(Settings::default()),
        Err(SettingsError::FirstRunInvalid(_))
    ));

    // Folder picker accepts the real game folder and updates the field.
    assert_eq!(
        setup.select_anno_path(Some(&game)),
        AnnoPathSelection::Accepted
    );
    assert_eq!(setup.game_path, game);
    let invalid = temp.path().join("invalid");
    fs::create_dir_all(&invalid).unwrap();
    assert_eq!(
        setup.select_anno_path(Some(&invalid)),
        AnnoPathSelection::InvalidFolder
    );
    assert_eq!(setup.game_path, game);
    assert_eq!(setup.select_anno_path(None), AnnoPathSelection::Cancelled);
    assert!(setup.validate().can_start);

    // Language buttons set UI + game language together (55352–55386).
    setup.set_ui_language(Language::English);
    assert_eq!(setup.language, Language::English);
    assert_eq!(setup.game_language.as_str(), "english");
    setup.set_ui_language(Language::German);
    assert_eq!(setup.game_language.as_str(), "german");
    setup.set_ui_language(Language::English);

    // User, base GUID (with legacy truncation) and texture quality.
    setup.user_name = "Alice".to_owned();
    setup.base_guid_input = "1400000123456".to_owned();
    setup.texture_quality = TextureQuality::Average;
    let validation = setup.validate();
    assert!(validation.can_start);
    assert!(validation.base_guid.truncated);
    assert_eq!(validation.base_guid.normalized, "1400000123");
    assert_eq!(validation.base_guid.value, Some(1_400_000_123));

    let started = setup.apply(Settings::default()).expect("apply setup");
    assert_eq!(started.texture_quality, TextureQuality::Average);
    let mut settings = started.settings;
    assert_eq!(settings.language, Language::English);
    assert_eq!(settings.game_language.as_str(), "english");
    assert_eq!(settings.game_path, game);
    assert_eq!(settings.user_name, "Alice");
    assert_eq!(settings.base_guid, 1_400_000_123);
    // Fresh apply replaces the synthetic default mapping: no ghost user.
    assert_eq!(
        settings.users,
        vec![UserBaseGuid::new("Alice", 1_400_000_123)]
    );
    // Non-dialog settings keep their defaults.
    assert_eq!(settings.editor, "notepad.exe");
    assert!(settings.intro);
    assert_eq!(settings.encoding, TextEncoding::Windows1252);

    // Persist: the user, language and GUID round-trip with no ghost entry.
    settings.save(temp.path()).expect("save setup");
    let load = Settings::load(temp.path()).expect("reload setup");
    assert_eq!(load.settings.user_name, "Alice");
    assert_eq!(
        load.settings.users,
        vec![UserBaseGuid::new("Alice", 1_400_000_123)]
    );
    assert_eq!(load.settings.language, Language::English);
    assert_eq!(load.settings.game_language.as_str(), "english");

    // Invalid base GUID rejects apply with a structured error.
    let mut bad_guid = setup.clone();
    bad_guid.base_guid_input = "14000abc00".to_owned();
    let error = bad_guid
        .apply(Settings::default())
        .expect_err("invalid base GUID");
    assert!(matches!(error, SettingsError::FirstRunInvalid(_)));
    assert!(error.to_string().contains("base GUID"));

    // Empty user name falls back to the default author.
    let mut blank_user = setup.clone();
    blank_user.user_name = "   ".to_owned();
    let started = blank_user.apply(Settings::default()).expect("blank user");
    assert_eq!(started.settings.user_name, DEFAULT_USER_NAME);
}

#[test]
fn ctrl_forced_setup_keeps_existing_config_and_repairs_stale_user_mapping() {
    let temp = scratch();
    let app = temp.path().join("app");
    let game = game_dir(temp.path());
    let mut existing = Settings {
        game_path: game.clone(),
        language: Language::French,
        game_language: game_language("french"),
        user_name: "Bob".to_owned(),
        base_guid: 1_400_002_000,
        users: vec![
            UserBaseGuid::new("Pogobuckel", 1_400_000_000),
            UserBaseGuid::new("Bob", 1_400_002_000),
        ],
        ..Settings::default()
    };
    existing.save(&app).expect("save existing config");

    let load = Settings::load(&app).expect("load existing config");
    assert!(load.report.existed);
    let lookup = |_: &str, _: &str| -> Option<String> { Some("Z:/ignored".to_owned()) };
    let no_env = |_: &str| -> Option<String> { None };
    let mut setup = FirstRunSetup::from_load(&load, &lookup, &no_env);
    assert_eq!(setup.game_path, game);
    assert_eq!(setup.user_name, "Bob");
    assert_eq!(setup.base_guid_input, "1400002000");
    assert_eq!(setup.language, Language::French);
    assert_eq!(setup.game_language.as_str(), "french");
    assert!(!setup.replace_users_on_apply);

    // Change the base GUID; the existing user's mapping must follow (65737
    // only added absent users and left stale mappings).
    setup.base_guid_input = "1400005000".to_owned();
    let started = setup
        .apply(load.settings.clone())
        .expect("apply ctrl setup");
    let settings = started.settings;
    assert_eq!(settings.user_name, "Bob");
    assert_eq!(settings.base_guid, 1_400_005_000);
    assert_eq!(
        settings.users,
        vec![
            UserBaseGuid::new("Pogobuckel", 1_400_000_000),
            UserBaseGuid::new("Bob", 1_400_005_000),
        ]
    );

    // Renaming the current user keeps the previous user mapping and adds the
    // new one (the old user remains available in the combo).
    let mut renamed = FirstRunSetup::from_settings(&settings);
    renamed.user_name = "Carol".to_owned();
    let started = renamed.apply(settings.clone()).expect("rename");
    assert_eq!(started.settings.user_name, "Carol");
    assert!(
        started
            .settings
            .users
            .contains(&UserBaseGuid::new("Bob", 1_400_005_000))
    );
    assert!(
        started
            .settings
            .users
            .contains(&UserBaseGuid::new("Carol", 1_400_005_000))
    );

    // A missing config uses fresh defaults from the registry/env resolver.
    let empty_app = temp.path().join("empty-app");
    fs::create_dir_all(&empty_app).unwrap();
    let fresh_load = Settings::load(&empty_app).expect("load missing");
    let setup = FirstRunSetup::from_load(&fresh_load, &lookup, &no_env);
    assert!(setup.replace_users_on_apply);
    assert_eq!(setup.game_path, PathBuf::from(r"Z:\ignored"));
}

// ---------------------------------------------------------------------------
// Registry and application-root discovery
// ---------------------------------------------------------------------------

#[test]
fn game_path_discovery_prefers_env_then_registry_then_default() {
    let lookup = |key: &str, value: &str| -> Option<String> {
        assert_eq!(key, ANNO_REGISTRY_KEY);
        assert_eq!(value, ANNO_REGISTRY_VALUE);
        Some("E:/Games/Anno 1800".to_owned())
    };
    let no_env = |_: &str| -> Option<String> { None };
    let resolution = resolve_game_path(&lookup, &no_env);
    assert_eq!(resolution.path, PathBuf::from(r"E:\Games\Anno 1800"));
    assert_eq!(resolution.source, GamePathSource::Registry);
    assert_eq!(resolution.raw.as_deref(), Some("E:/Games/Anno 1800"));

    let env =
        |name: &str| -> Option<String> { (name == GAME_PATH_ENV).then(|| "F:/Anno".to_owned()) };
    let resolution = resolve_game_path(&lookup, &env);
    assert_eq!(resolution.path, PathBuf::from(r"F:\Anno"));
    assert_eq!(resolution.source, GamePathSource::Environment);
    assert_eq!(resolution.raw.as_deref(), Some("F:/Anno"));

    let empty_registry = |_: &str, _: &str| -> Option<String> { Some("  ".to_owned()) };
    let resolution = resolve_game_path(&empty_registry, &no_env);
    assert_eq!(resolution.path, PathBuf::from(DEFAULT_GAME_PATH));
    assert_eq!(resolution.source, GamePathSource::Default);
    assert_eq!(resolution.raw, None);

    assert_eq!(
        resolve_game_path(&|_: &str, _: &str| None::<String>, &no_env).source,
        GamePathSource::Default
    );
    let blank_env = |_: &str| -> Option<String> { Some("   ".to_owned()) };
    assert_eq!(
        resolve_game_path(&|_: &str, _: &str| None::<String>, &blank_env).source,
        GamePathSource::Default
    );
}

#[test]
fn app_paths_mirror_distribution_layout_and_create_work_dirs() {
    let temp = scratch();
    let root = temp.path().join("ModTool");
    let paths = AppPaths::new(&root);
    assert_eq!(paths.root(), root);
    assert_eq!(paths.config_file(), root.join("AssetEditor.ini"));
    assert_eq!(paths.no_welcome(), root.join("no_welcome"));
    assert_eq!(paths.models_flag(), root.join("models"));
    assert_eq!(paths.temp_dir(), root.join("Temp"));
    assert_eq!(
        paths.running_marker(),
        root.join("Temp").join("app_running")
    );
    assert_eq!(paths.res_dir(), root.join("res"));
    assert_eq!(
        paths.intro_source_dir(),
        root.join("res").join("ModToolLogo")
    );
    assert_eq!(paths.source_xml_dir(), root.join("source_xml"));
    assert_eq!(
        paths.assets_xml(),
        root.join("source_xml").join("assets.xml")
    );
    assert_eq!(
        paths.texts_xml(&game_language("english")),
        root.join("source_xml").join("texts_english.xml")
    );
    assert_eq!(
        paths.templates_xml(),
        root.join("source_xml").join("templates.xml")
    );
    assert_eq!(
        paths.properties_xml(),
        root.join("source_xml").join("properties.xml")
    );
    assert_eq!(paths.output_dir(), root.join("_ASSETS_"));
    assert_eq!(paths.new_mods_dir(), root.join("new_mods"));
    assert_eq!(
        paths.new_mods_packages_dir(),
        root.join("new_mods_packages")
    );
    assert_eq!(paths.editor_files_dir(), root.join("EditorFiles"));
    assert_eq!(
        paths.editor_files_all_dir(),
        root.join("EditorFiles").join("_tAll")
    );
    assert_eq!(paths.modgraphics_dir(), root.join("modgraphics"));
    assert_eq!(paths.local_dir(), root.join("local"));
    assert_eq!(paths.html_dir(), root.join("html"));

    // INILOAD creates only new_mods and new_mods_packages at parse time.
    paths.ensure_working_dirs().expect("create working dirs");
    assert!(paths.new_mods_dir().is_dir());
    assert!(paths.new_mods_packages_dir().is_dir());
    assert!(!paths.temp_dir().exists());

    let from_exe = AppPaths::from_exe(Path::new(r"C:\ModTool\bin\modtool.exe")).expect("exe dir");
    assert_eq!(from_exe.root(), Path::new(r"C:\ModTool\bin"));
    assert!(AppPaths::from_exe(Path::new("")).is_none());
}

// ---------------------------------------------------------------------------
// no_welcome and SHOWFIRSTRUN
// ---------------------------------------------------------------------------

#[test]
fn first_run_marker_matches_legacy_utf8_bytes() {
    let temp = scratch();
    let app = temp.path().join("app");
    fs::create_dir_all(&app).unwrap();
    assert!(first_run_due(&app));
    assert!(read_welcome_marker(&app).is_none());

    let outcome = show_first_run(&app, Language::English).expect("show first run");
    assert_eq!(outcome.version, APP_VERSION);
    assert_eq!(outcome.version, "24.10.2022");
    assert_eq!(outcome.marker_path, app.join("no_welcome"));
    assert_eq!(outcome.target.anchor, Some(HelpAnchor::Welcome));
    assert!(outcome.target.uri.ends_with("#welcome"));
    assert_eq!(outcome.target.tag, "welcome");

    // Observed original marker (`restart/state/no_welcome`, 109 B): UTF-8
    // without BOM, CRLF, `Lösch` as `4C C3 B6 73 63 68`, trailing CRLF.
    let bytes = fs::read(&outcome.marker_path).expect("read marker");
    let expected: &[u8] = b"24.10.2022\r\nL\xc3\xb6sch mich, um die Willkommen-Seite wieder zu zeigen.\r\nDelete me to show welcome screen again.\r\n";
    assert_eq!(expected.len(), 109);
    assert_eq!(bytes, expected);
    assert_eq!(bytes.len(), 109);
    assert!(
        !bytes.starts_with(&[0xEF, 0xBB, 0xBF]),
        "no UTF-8 BOM in the original marker"
    );
    assert!(
        !bytes.contains(&0xF6),
        "the original marker is UTF-8, not CP1252 (ö = C3 B6)"
    );
    let text = decode_text(&bytes).0;
    assert!(text.starts_with("24.10.2022\r\n"));
    assert!(text.contains("Lösch mich, um die Willkommen-Seite wieder zu zeigen.\r\n"));
    assert!(text.ends_with("Delete me to show welcome screen again.\r\n"));

    assert!(!first_run_due(&app));
    assert!(!first_run_due_with_version(&app, APP_VERSION));
    assert!(first_run_due_with_version(&app, "12.11.2022"));
    let marker = read_welcome_marker(&app).expect("read marker");
    assert_eq!(marker.version, APP_VERSION);
    assert_eq!(
        marker.hints,
        vec![
            WELCOME_HINT_GERMAN.to_owned(),
            WELCOME_HINT_ENGLISH.to_owned()
        ]
    );

    // A 5.55 marker suppresses the welcome for 5.55 only; 5.5's version
    // differs from 5.55's, so the 5.5 app shows the welcome again.
    write_welcome_marker(&app, "12.11.2022").expect("write 5.55 marker");
    assert!(!first_run_due_with_version(&app, "12.11.2022"));
    assert!(first_run_due(&app));

    // A marker edited in a UTF-8/LF editor is still understood.
    write_file(&app.join("no_welcome"), "12.11.2022\ncustom hint\n");
    let marker = read_welcome_marker(&app).expect("UTF-8/LF marker");
    assert_eq!(marker.version, "12.11.2022");
    assert_eq!(marker.hints, vec!["custom hint".to_owned()]);
    assert!(!first_run_due_with_version(&app, "12.11.2022"));

    // A marker saved by Notepad as UTF-16LE (BOM + units) is also understood.
    let utf16_text = "12.11.2022\r\nutf16 hint\r\n";
    let mut utf16: Vec<u8> = vec![0xFF, 0xFE];
    for unit in utf16_text.encode_utf16() {
        utf16.extend_from_slice(&unit.to_le_bytes());
    }
    write_file(&app.join("no_welcome"), &utf16);
    let marker = read_welcome_marker(&app).expect("UTF-16LE marker");
    assert_eq!(marker.version, "12.11.2022");
    assert_eq!(marker.hints, vec!["utf16 hint".to_owned()]);
    assert!(!first_run_due_with_version(&app, "12.11.2022"));

    // An empty marker (bad first line) and a missing marker mean first run.
    write_file(&app.join("no_welcome"), "");
    assert!(first_run_due(&app));
    fs::remove_file(app.join("no_welcome")).unwrap();
    assert!(first_run_due(&app));
}
