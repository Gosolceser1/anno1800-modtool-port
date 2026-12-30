use super::*;

// ---------------------------------------------------------------------------
// INISAVE / INILOAD round trips and encodings
// ---------------------------------------------------------------------------

#[test]
fn save_and_load_round_trip_preserves_every_field() {
    let temp = scratch();
    let app = temp.path().join("app");
    write_file(
        &app.join("source_xml").join("texts_english.xml"),
        "<TextExport/>",
    );

    let mut settings = Settings {
        language: Language::English,
        game_language: game_language("english"),
        game_path: PathBuf::from(r"D:\Games\Anno 1800"),
        editor: r"C:\Tools\Notepad++\notepad++.exe".to_owned(),
        app_mode: AppMode::Vehicle,
        window_x: 120,
        window_y: 240,
        base_guid: 1_400_123_000,
        switch_effect: true,
        scan_anno_mod_folder: false,
        use_cache: false,
        use_global_menu: false,
        item_preview: false,
        backup_mods: true,
        auto_install: false,
        auto_install_models: true,
        desaturate_value: 42,
        manual_guid: true,
        list_font: "Segoe UI".to_owned(),
        docklands_autosave: true,
        research_autosave: true,
        docklands_bonus: false,
        use_f_keys: true,
        research_bonus: false,
        user_name: "Jürgen Müller".to_owned(),
        latest_data_file: "data23.rda".to_owned(),
        hide_unsupported: false,
        animation: false,
        create_reset_triggers: true,
        pck_overwrite: true,
        pck_create_info: false,
        modtool_first: false,
        listview_style: 3,
        auto_ship_cargo: false,
        debug: true,
        warning_ignore: true,
        last_product: "2000000001".to_owned(),
        last_farm: "2000000002".to_owned(),
        last_factory: "2000000003".to_owned(),
        last_item: "2000000004".to_owned(),
        last_vehicle: "2000000005".to_owned(),
        last_public: "2000000006".to_owned(),
        auto_handle_main_factory: false,
        xmllint_options: "--format --xpath=a=b".to_owned(),
        deep_scan: false,
        intro: false,
        users: vec![
            UserBaseGuid::new("Jürgen Müller", 1_400_123_000),
            UserBaseGuid::new("Bob", 1_400_200_000),
        ],
        extra_lines: vec![
            "# custom comment".to_owned(),
            "future_key=kept=value".to_owned(),
            "bare legacy line".to_owned(),
        ],
        extra_user_lines: vec!["malformed user entry".to_owned()],
        ..Settings::default()
    };

    let outcome = settings.save(&app).expect("save configuration");
    assert_eq!(outcome.path, app.join("AssetEditor.ini"));
    assert_eq!(outcome.encoding, TextEncoding::Windows1252);
    assert!(!outcome.upgraded_encoding);
    assert_eq!(settings.encoding, TextEncoding::Windows1252);

    let bytes = fs::read(&outcome.path).expect("read config");
    let text = decode_text(&bytes).0;
    assert!(
        !text.replace("\r\n", "").contains('\n'),
        "all lines use CRLF"
    );
    assert!(text.contains("user_name=Jürgen Müller\r\n"));
    assert!(text.contains("gamepath=D:\\Games\\Anno 1800\r\n"));
    assert!(text.contains("editor=C:\\Tools\\Notepad++\\notepad++.exe\r\n"));
    assert!(text.contains("xmllint_options=--format --xpath=a=b\r\n"));
    assert!(
        text.contains(
            "# custom comment\r\nfuture_key=kept=value\r\nbare legacy line\r\n<users>\r\n"
        )
    );
    assert!(text.contains(
        "Jürgen Müller=1400123000\r\nBob=1400200000\r\nmalformed user entry\r\n</users>\r\n"
    ));

    let load = Settings::load(&app).expect("load configuration");
    assert!(load.report.existed);
    assert_eq!(load.report.encoding, TextEncoding::Windows1252);
    assert_eq!(load.report.bytes, bytes.len());
    assert_eq!(load.report.keys_loaded, 46);
    assert_eq!(load.report.unknown_keys, 1);
    assert_eq!(load.report.users_loaded, 2);
    assert!(!load.report.legacy_lang_gui_de);
    assert!(!load.report.game_texts_missing);
    // Only the preserved malformed user line is reported.
    assert_eq!(load.report.warnings.len(), 1);
    assert!(load.report.warnings[0].contains("malformed <users> entry"));
    assert_eq!(load.settings, settings);

    // A second save is byte-for-byte identical.
    let first_bytes = fs::read(&outcome.path).expect("read first save");
    let mut reloaded = load.settings.clone();
    let second = reloaded.save(&app).expect("save again");
    assert_eq!(second.encoding, TextEncoding::Windows1252);
    assert_eq!(
        fs::read(&second.path).expect("read second save"),
        first_bytes
    );
}

#[test]
fn legacy_windows1252_ini_round_trips_without_encoding_corruption() {
    let temp = scratch();
    let app = temp.path().join("app");
    fs::create_dir_all(&app).unwrap();
    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"lang_gui=1\r\nlang=german\r\ngamepath=C:\\Games\\Anno 1800\r\n");
    bytes.extend_from_slice(b"base_guid=1400001000\r\n");
    bytes.extend_from_slice(b"user_name=J\xfcrgen\r\n");
    bytes.extend_from_slice(b"<users>\r\nJ\xfcrgen=1400001000\r\n</users>\r\n");
    write_file(&app.join("AssetEditor.ini"), &bytes);

    let load = Settings::load(&app).expect("load ANSI config");
    assert_eq!(load.report.encoding, TextEncoding::Windows1252);
    assert_eq!(load.settings.user_name, "Jürgen");
    assert_eq!(load.settings.base_guid, 1_400_001_000);
    assert_eq!(
        load.settings.users,
        vec![UserBaseGuid::new("Jürgen", 1_400_001_000)]
    );
    assert!(
        load.report.warnings.is_empty(),
        "{:?}",
        load.report.warnings
    );

    let mut settings = load.settings;
    let outcome = settings.save(&app).expect("save ANSI config");
    assert_eq!(outcome.encoding, TextEncoding::Windows1252);
    assert!(!outcome.upgraded_encoding);
    let saved = fs::read(&outcome.path).expect("read saved config");
    assert!(saved.contains(&0xFC), "Jürgen keeps its CP1252 0xFC byte");
    assert!(!saved.windows(2).any(|pair| pair == [0xC3, 0xBC]));
    let reloaded = Settings::load(&app).expect("reload").settings;
    assert_eq!(reloaded.user_name, "Jürgen");
    assert_eq!(reloaded.encoding, TextEncoding::Windows1252);
}

#[test]
fn utf8_bom_and_lf_input_round_trip_with_bom_and_crlf() {
    let temp = scratch();
    let app = temp.path().join("app");
    fs::create_dir_all(&app).unwrap();
    let text = "lang_gui=0\nlang=english\ngamepath=D:\\Anno\nbase_guid=1400001000\nuser_name=Иван 🙂\n<users>\nИван 🙂=1400001000\n</users>\n";
    let mut bytes = vec![0xEF, 0xBB, 0xBF];
    bytes.extend_from_slice(text.as_bytes());
    write_file(&app.join("AssetEditor.ini"), &bytes);

    let load = Settings::load(&app).expect("load UTF-8 BOM config");
    assert_eq!(load.report.encoding, TextEncoding::Utf8Bom);
    assert_eq!(load.settings.language, Language::English);
    assert_eq!(load.settings.user_name, "Иван 🙂");
    assert_eq!(load.settings.game_path, PathBuf::from(r"D:\Anno"));
    assert_eq!(
        load.settings.users,
        vec![UserBaseGuid::new("Иван 🙂", 1_400_001_000)]
    );

    let mut settings = load.settings;
    let outcome = settings.save(&app).expect("save BOM config");
    assert_eq!(outcome.encoding, TextEncoding::Utf8Bom);
    assert!(!outcome.upgraded_encoding);
    let saved = fs::read(&outcome.path).expect("read saved");
    assert!(saved.starts_with(&[0xEF, 0xBB, 0xBF]));
    let saved_text = std::str::from_utf8(&saved[3..]).expect("UTF-8 body");
    assert!(!saved_text.replace("\r\n", "").contains('\n'));
    assert!(saved_text.contains("user_name=Иван 🙂\r\n"));
    let reloaded = Settings::load(&app).expect("reload").settings;
    assert_eq!(reloaded, settings);
}

#[test]
fn unrepresentable_ansi_value_upgrades_to_utf8_without_data_loss() {
    let temp = scratch();
    let app = temp.path().join("app");
    let mut settings = Settings::default();
    assert_eq!(settings.encoding, TextEncoding::Windows1252);
    settings.user_name = "Иван".to_owned();
    settings.users = vec![UserBaseGuid::new("Иван", settings.base_guid)];
    let outcome = settings.save(&app).expect("save Cyrillic user name");
    assert_eq!(outcome.encoding, TextEncoding::Utf8);
    assert!(outcome.upgraded_encoding);
    assert_eq!(settings.encoding, TextEncoding::Utf8);
    let bytes = fs::read(&outcome.path).expect("read saved");
    assert!(!bytes.starts_with(&[0xEF, 0xBB, 0xBF]));
    let load = Settings::load(&app).expect("load upgraded config");
    assert_eq!(load.report.encoding, TextEncoding::Utf8);
    assert_eq!(load.settings.user_name, "Иван");
    assert_eq!(load.settings.encoding, TextEncoding::Utf8);
}

#[test]
fn encoding_primitives_cover_cp1252_specials_and_undefined_bytes() {
    // Euro, typographic quotes, en/em dash, trademark and German umlauts.
    let text = "€ ‚ ƒ „ … † ‡ ˆ ‰ Š ‹ Œ Ž ‘ ’ “ ” • – — ˜ ™ š › œ ž Ÿ ÄÖÜäöüß";
    let bytes = encode_text(text, TextEncoding::Windows1252).expect("CP1252-encodable");
    let (decoded, encoding) = decode_text(&bytes);
    assert_eq!(encoding, TextEncoding::Windows1252);
    assert_eq!(decoded, text);

    // Undefined bytes map to C1 controls and round-trip byte-exactly.
    let raw = [0x81u8, 0x8D, 0x8F, 0x90, 0x9D, 0xF6];
    let (decoded, encoding) = decode_text(&raw);
    assert_eq!(encoding, TextEncoding::Windows1252);
    assert_eq!(decoded, "\u{81}\u{8D}\u{8F}\u{90}\u{9D}ö");
    assert_eq!(
        encode_text(&decoded, TextEncoding::Windows1252).expect("round trip undefined bytes"),
        raw
    );

    // Cyrillic/emoji are not representable in Windows-1252.
    let error = encode_text("Иван", TextEncoding::Windows1252).expect_err("must fail");
    match error {
        SettingsError::Encode { encoding, .. } => {
            assert_eq!(encoding, TextEncoding::Windows1252);
        }
        other => panic!("unexpected error: {other}"),
    }
    assert_eq!(
        encode_text("abc", TextEncoding::Utf8).unwrap(),
        b"abc".to_vec()
    );
    assert_eq!(
        encode_text("abc", TextEncoding::Utf8Bom).unwrap(),
        vec![0xEF, 0xBB, 0xBF, b'a', b'b', b'c']
    );
    assert_eq!(TextEncoding::default(), TextEncoding::Windows1252);
    assert_eq!(TextEncoding::Windows1252.name(), "Windows-1252");
    assert_eq!(TextEncoding::Utf8.to_string(), "UTF-8");
}
