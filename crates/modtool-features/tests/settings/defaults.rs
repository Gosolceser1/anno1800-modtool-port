use super::*;

// ---------------------------------------------------------------------------
// Defaults and the INI schema
// ---------------------------------------------------------------------------

#[test]
fn defaults_match_effective_autoin_values_and_full_schema() {
    let settings = Settings::default();

    assert_eq!(settings.encoding, TextEncoding::Windows1252);
    assert_eq!(settings.language, Language::German);
    assert_eq!(settings.game_language.as_str(), "german");
    assert_eq!(settings.game_path, PathBuf::from(r"C:\Games\Anno 1800"));
    assert_eq!(settings.editor, "notepad.exe");
    assert_eq!(settings.app_mode, AppMode::Product);
    assert_eq!(settings.window_x, -1);
    assert_eq!(settings.window_y, -1);
    // INILOAD 55252–55257: -1 coordinates centre the 1600×692 window.
    assert_eq!(settings.window_origin(1920, 1080), (160, 194));
    assert_eq!(settings.window_origin(1366, 768), (-117, 38));
    assert_eq!(settings.window_origin(1600, 692), (0, 0));
    let mut positioned = settings.clone();
    positioned.window_x = 120;
    positioned.window_y = 240;
    assert_eq!(positioned.window_origin(1920, 1080), (120, 240));
    // A single -1 centres both axes (the original condition is `Or`).
    positioned.window_y = -1;
    assert_eq!(positioned.window_origin(1920, 1080), (160, 194));
    assert_eq!(settings.base_guid, 1_400_000_000);
    assert!(!settings.switch_effect);
    assert!(settings.scan_anno_mod_folder);
    assert!(settings.use_cache);
    assert!(settings.use_global_menu);
    assert!(settings.item_preview);
    assert!(!settings.backup_mods);
    assert!(settings.auto_install);
    assert!(!settings.auto_install_models);
    assert_eq!(settings.desaturate_value, 0);
    assert!(!settings.manual_guid);
    assert_eq!(settings.list_font, "Bookman Old Style");
    assert!(!settings.docklands_autosave);
    assert!(!settings.research_autosave);
    assert!(settings.docklands_bonus);
    assert!(!settings.use_f_keys);
    assert!(settings.research_bonus);
    assert_eq!(settings.user_name, "Pogobuckel");
    assert_eq!(settings.latest_data_file, "data22.rda");
    assert!(settings.hide_unsupported);
    assert!(settings.animation);
    assert!(!settings.create_reset_triggers);
    assert!(!settings.pck_overwrite);
    assert!(settings.pck_create_info);
    assert!(settings.modtool_first);
    assert_eq!(settings.listview_style, 1);
    assert!(settings.auto_ship_cargo);
    assert!(!settings.debug);
    assert!(!settings.warning_ignore);
    assert_eq!(settings.last_product, "1010192");
    assert_eq!(settings.last_farm, "1010330");
    assert_eq!(settings.last_factory, "1010324");
    assert_eq!(settings.last_item, "192450");
    assert_eq!(settings.last_vehicle, "112084");
    assert_eq!(settings.last_public, "1010362");
    assert!(settings.auto_handle_main_factory);
    assert_eq!(settings.xmllint_options, "--format --encode ISO-8859-1");
    assert!(settings.deep_scan);
    assert!(settings.intro);
    assert_eq!(
        settings.users,
        vec![UserBaseGuid::new("Pogobuckel", 1_400_000_000)]
    );
    assert_eq!(settings.sort_prefix(), "_");

    // Exact INISAVE key order: the 44 legacy keys, then the `<users>` block.
    // `deepscan`/`intro` are non-default-only keys and are omitted at their
    // default (`true`) so the file keeps the original 923-byte evidence shape.
    let expected = crlf(
        r#"
lang_gui=1
lang=german
gamepath=C:\Games\Anno 1800
editor=notepad.exe
appmode=1
screenX=-1
screenY=-1
base_guid=1400000000
switch_effect=0
scan_anno_mod_folder=1
use_cache=1
use_global_menu=1
item_preview=1
backup_mods=0
autoinstall=1
autoinstallmodels=0
desaturate_value=0
manual_guid=0
list_font=Bookman Old Style
docklands_autosave=0
research_autosave=0
docklands_bonus=1
use_f_keys=0
research_bonus=1
user_name=Pogobuckel
latest_datafile=data22.rda
hide_unsupported=1
animation=1
resettriggers=0
pck_overwrite=0
pck_create_info=1
modtool_first=1
listview=1
g_autoShipCargo=1
g_debug=0
warning_ignore=0
last_product=1010192
last_farm=1010330
last_factory=1010324
last_item=192450
last_vehicle=112084
last_public=1010362
auto_isMainFactory=1
xmllint_options=--format --encode ISO-8859-1
<users>
Pogobuckel=1400000000
</users>
"#,
    );
    assert_eq!(settings.render_ini(), expected);
    assert!(!settings.render_ini().contains("\n\n"));
    assert!(!settings.render_ini().contains("deepscan="));
    assert!(!settings.render_ini().contains("intro="));
}

/// Observed original startup `AssetEditor.ini` (`restart/state/AssetEditor.ini`,
/// 923 bytes): effective defaults plus the sandbox `gamepath` and the
/// automation-relocated window coordinates. No `deepscan`/`intro` keys, no
/// BOM, 47 CRLF-terminated lines ending with `</users>\r\n`.
fn evidence_startup_ini() -> String {
    crlf(
        r#"
lang_gui=1
lang=german
gamepath=C:\Games\Test folder for ModTool settings-with-a-long-\fake-anno
editor=notepad.exe
appmode=1
screenX=2587
screenY=27
base_guid=1400000000
switch_effect=0
scan_anno_mod_folder=1
use_cache=1
use_global_menu=1
item_preview=1
backup_mods=0
autoinstall=1
autoinstallmodels=0
desaturate_value=0
manual_guid=0
list_font=Bookman Old Style
docklands_autosave=0
research_autosave=0
docklands_bonus=1
use_f_keys=0
research_bonus=1
user_name=Pogobuckel
latest_datafile=data22.rda
hide_unsupported=1
animation=1
resettriggers=0
pck_overwrite=0
pck_create_info=1
modtool_first=1
listview=1
g_autoShipCargo=1
g_debug=0
warning_ignore=0
last_product=1010192
last_farm=1010330
last_factory=1010324
last_item=192450
last_vehicle=112084
last_public=1010362
auto_isMainFactory=1
xmllint_options=--format --encode ISO-8859-1
<users>
Pogobuckel=1400000000
</users>
"#,
    )
}

/// Observed original exit `AssetEditor.ini-final` (924 bytes): the startup
/// file after switching to English/Public Editor and exiting auto-install
/// models off, with the window moved to 2633/73.
fn evidence_final_ini() -> String {
    crlf(
        r#"
lang_gui=0
lang=english
gamepath=C:\Games\Test folder for ModTool settings-with-a-long-\fake-anno
editor=notepad.exe
appmode=6
screenX=2633
screenY=73
base_guid=1400000000
switch_effect=0
scan_anno_mod_folder=1
use_cache=1
use_global_menu=1
item_preview=1
backup_mods=0
autoinstall=1
autoinstallmodels=1
desaturate_value=0
manual_guid=0
list_font=Bookman Old Style
docklands_autosave=0
research_autosave=0
docklands_bonus=1
use_f_keys=0
research_bonus=1
user_name=Pogobuckel
latest_datafile=data22.rda
hide_unsupported=1
animation=1
resettriggers=0
pck_overwrite=0
pck_create_info=1
modtool_first=1
listview=1
g_autoShipCargo=1
g_debug=0
warning_ignore=0
last_product=1010192
last_farm=1010330
last_factory=1010324
last_item=192450
last_vehicle=112084
last_public=1010362
auto_isMainFactory=1
xmllint_options=--format --encode ISO-8859-1
<users>
Pogobuckel=1400000000
</users>
"#,
    )
}

#[test]
fn first_run_ini_save_matches_923_byte_evidence_and_reloads() {
    let temp = scratch();
    let app = temp.path().join("app");
    let mut settings = Settings {
        game_path: PathBuf::from(
            r"C:\Games\Test folder for ModTool settings-with-a-long-\fake-anno",
        ),
        window_x: 2587,
        window_y: 27,
        ..Settings::default()
    };
    let outcome = settings.save(&app).expect("save first-run ini");
    assert_eq!(outcome.path, app.join("AssetEditor.ini"));
    assert_eq!(outcome.encoding, TextEncoding::Windows1252);
    assert!(!outcome.upgraded_encoding);

    let expected = evidence_startup_ini();
    assert_eq!(expected.len(), 923);
    assert_eq!(outcome.bytes, 923);
    let bytes = fs::read(&outcome.path).expect("read saved ini");
    assert_eq!(bytes.len(), 923);
    assert_eq!(bytes, expected.as_bytes());
    assert!(
        !bytes.starts_with(&[0xEF, 0xBB, 0xBF]),
        "the original INI has no BOM"
    );
    assert_eq!(bytes.iter().filter(|&&byte| byte == b'\r').count(), 47);
    assert_eq!(bytes.iter().filter(|&&byte| byte == b'\n').count(), 47);
    assert!(bytes.ends_with(b"</users>\r\n"));
    assert!(!bytes.windows(9).any(|window| window == b"deepscan="));
    assert!(!bytes.windows(6).any(|window| window == b"intro="));

    // Loading the evidence file recovers the same settings and saves
    // byte-identically.
    let load = Settings::load(&app).expect("load evidence ini");
    assert!(load.report.existed);
    assert_eq!(load.report.path, app.join("AssetEditor.ini"));
    assert_eq!(load.report.bytes, 923);
    // The all-ASCII evidence file is valid UTF-8 (byte-identical to ANSI).
    assert_eq!(load.report.encoding, TextEncoding::Utf8);
    assert_eq!(load.report.keys_loaded, 44);
    assert_eq!(load.report.unknown_keys, 0);
    assert_eq!(load.report.users_loaded, 1);
    assert!(!load.report.legacy_lang_gui_de);
    assert!(
        load.report.warnings.is_empty(),
        "{:?}",
        load.report.warnings
    );
    assert_eq!(load.settings.encoding, TextEncoding::Utf8);
    assert_eq!(load.settings.game_path, settings.game_path);
    assert_eq!(load.settings.window_x, 2587);
    assert_eq!(load.settings.window_y, 27);
    assert!(load.settings.deep_scan);
    assert!(load.settings.intro);
    let mut expected_settings = settings.clone();
    expected_settings.encoding = TextEncoding::Utf8;
    assert_eq!(load.settings, expected_settings);

    let mut reloaded = load.settings;
    let again = reloaded.save(&app).expect("re-save evidence ini");
    assert_eq!(again.encoding, TextEncoding::Utf8);
    assert!(!again.upgraded_encoding);
    assert_eq!(again.bytes, 923);
    assert_eq!(fs::read(&again.path).unwrap(), expected.as_bytes());
}

#[test]
fn exit_ini_924_byte_evidence_round_trips_byte_exactly() {
    let temp = scratch();
    let app = temp.path().join("app");
    let expected = evidence_final_ini();
    assert_eq!(expected.len(), 924);
    write_file(&app.join("AssetEditor.ini"), expected.as_bytes());

    let load = Settings::load(&app).expect("load final evidence ini");
    assert_eq!(load.report.bytes, 924);
    // All-ASCII evidence: detected as UTF-8, byte-identical to ANSI.
    assert_eq!(load.report.encoding, TextEncoding::Utf8);
    assert_eq!(load.report.keys_loaded, 44);
    assert_eq!(load.report.users_loaded, 1);
    assert!(
        load.report.warnings.is_empty(),
        "{:?}",
        load.report.warnings
    );
    let settings = &load.settings;
    assert_eq!(settings.language, Language::English);
    assert_eq!(settings.game_language.as_str(), "english");
    assert_eq!(settings.app_mode, AppMode::Public);
    assert_eq!(settings.window_x, 2633);
    assert_eq!(settings.window_y, 73);
    assert!(settings.auto_install_models);
    assert_eq!(settings.base_guid, 1_400_000_000);
    assert_eq!(
        settings.users,
        vec![UserBaseGuid::new("Pogobuckel", 1_400_000_000)]
    );

    let mut reloaded = load.settings.clone();
    let outcome = reloaded.save(&app).expect("re-save final evidence ini");
    assert_eq!(outcome.encoding, TextEncoding::Utf8);
    assert!(!outcome.upgraded_encoding);
    assert_eq!(outcome.bytes, 924);
    let bytes = fs::read(&outcome.path).unwrap();
    assert_eq!(bytes.len(), 924);
    assert_eq!(bytes, expected.as_bytes());
    assert_eq!(reloaded, load.settings);
}

#[test]
fn deepscan_and_intro_keys_are_only_saved_when_non_default() {
    let default = Settings::default();
    assert!(!default.render_ini().contains("deepscan="));
    assert!(!default.render_ini().contains("intro="));

    // Non-default values are appended after the 44 legacy keys, in the port's
    // documented order, and round-trip.
    let off = Settings {
        deep_scan: false,
        intro: false,
        ..Settings::default()
    };
    let rendered = off.render_ini();
    assert!(rendered.contains(
        "xmllint_options=--format --encode ISO-8859-1\r\ndeepscan=0\r\nintro=0\r\n<users>\r\n"
    ));
    let parsed = Settings::parse(&rendered);
    assert!(!parsed.settings.deep_scan);
    assert!(!parsed.settings.intro);
    assert_eq!(parsed.keys_loaded, 46);
    assert!(parsed.warnings.is_empty(), "{:?}", parsed.warnings);
    assert_eq!(parsed.settings.render_ini(), rendered);

    // Only one non-default key is emitted when only one differs.
    let only_intro = Settings {
        intro: false,
        ..Settings::default()
    };
    let rendered = only_intro.render_ini();
    assert!(!rendered.contains("deepscan="));
    assert!(rendered.contains("intro=0\r\n<users>\r\n"));
    let parsed = Settings::parse(&rendered);
    assert!(parsed.settings.deep_scan);
    assert!(!parsed.settings.intro);

    // A legacy file without the keys loads them as the original defaults.
    let parsed = Settings::parse("lang_gui=1\r\nlang=german\r\n");
    assert!(parsed.settings.deep_scan);
    assert!(parsed.settings.intro);
}

#[test]
fn app_mode_and_guid_ranges_match_source_constants() {
    assert_eq!(AppMode::ALL.len(), 6);
    for (index, mode) in AppMode::ALL.into_iter().enumerate() {
        assert_eq!(mode.index() as usize, index + 1);
        assert_eq!(AppMode::from_index(i64::from(mode.index())), Some(mode));
    }
    assert_eq!(AppMode::from_index(0), None);
    assert_eq!(AppMode::from_index(7), None);
    assert_eq!(
        (BASE_GUID_LOWEST, BASE_GUID_HIGHEST),
        (1_400_000_000, 2_100_000_000)
    );
    assert_eq!((GUID_MIN, GUID_MAX), (BASE_GUID_LOWEST, BASE_GUID_HIGHEST));
    assert_eq!(APP_VERSION, "24.10.2022");
    assert_eq!(MAIN_WINDOW_WIDTH, 1600);
    assert_eq!(MAIN_WINDOW_HEIGHT, 692);
    assert_eq!(TextureQuality::ALL.len(), 6);
    assert_eq!(TextureQuality::default(), TextureQuality::Good);
    assert_eq!(TextureQuality::Good.index(), 2);
    assert_eq!(TextureQuality::NoTextures.index(), 999);
    for quality in TextureQuality::ALL {
        assert_eq!(TextureQuality::from_index(quality.index()), Some(quality));
    }
    assert_eq!(TextureQuality::from_index(5), None);
}
