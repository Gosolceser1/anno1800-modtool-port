//! Integration tests for the AutoIt settings / INI / first-run / registry /
//! help / global-options / About backend port.
//!
//! All tests are English-only and use synthetic files in `tempfile`
//! directories. Read-only references to the shipped distribution under
//! `ModTool_5.5/ModTool` verify help anchors, the intro source tree and the
//! absence of a real `AssetEditor.ini`; those tests skip gracefully when the
//! distribution is not present. No test writes into the repository.

use std::cell::Cell;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use modtool_core::asset_xml::Document;
use modtool_features::buildmenu::IconTable;
use modtool_features::guid::GuidCache;
use modtool_features::settings::*;
use modtool_features::translation::{GameLanguage, Language};
use modtool_mods::guid::Guid;
use tempfile::TempDir;

// ---------------------------------------------------------------------------
// Shared helpers
// ---------------------------------------------------------------------------

fn scratch() -> TempDir {
    tempfile::tempdir().expect("create temporary directory")
}

fn write_file(path: &Path, bytes: impl AsRef<[u8]>) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create parent directory");
    }
    fs::write(path, bytes).expect("write fixture file");
}

/// Convert a raw LF fixture into the CRLF text the port writes.
fn crlf(raw: &str) -> String {
    raw.strip_prefix('\n').unwrap_or(raw).replace('\n', "\r\n")
}

/// Create a synthetic Anno game folder (`maindata\data0.rda`).
fn game_dir(root: &Path) -> PathBuf {
    let game = root.join("game");
    write_file(&game.join("maindata").join("data0.rda"), b"rda");
    game
}

/// Create a synthetic first-run application root with `res\ModToolLogo`.
fn app_with_intro(root: &Path) -> PathBuf {
    let app = root.join("app");
    write_file(
        &app.join("res")
            .join("ModToolLogo")
            .join("data/config/export/main/asset/assets.xml"),
        "<ModOps/>",
    );
    write_file(
        &app.join("res")
            .join("ModToolLogo")
            .join("data/ui/video/intro_vid.bik"),
        b"bik",
    );
    app
}

fn game_language(name: &str) -> GameLanguage {
    GameLanguage::new(name).expect("valid game language")
}

fn cargo(pairs: &[(&str, u32)]) -> Vec<CargoEntry> {
    pairs
        .iter()
        .map(|(product, amount)| CargoEntry::new(*product, *amount))
        .collect()
}

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("workspace root")
        .to_path_buf()
}

fn distribution_modtool_dir() -> Option<PathBuf> {
    let dir = workspace_root().join("ModTool_5.5").join("ModTool");
    dir.is_dir().then_some(dir)
}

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
gamepath=C:\Users\vadim\Desktop\ModTool_5.5\target\tmp\orig-run\fake-anno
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
gamepath=C:\Users\vadim\Desktop\ModTool_5.5\target\tmp\orig-run\fake-anno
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
            r"C:\Users\vadim\Desktop\ModTool_5.5\target\tmp\orig-run\fake-anno",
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
    assert_eq!(APP_VERSION_5_55, "12.11.2022");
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

// ---------------------------------------------------------------------------
// Parser robustness: keys, unknowns, legacy forms, malformed values
// ---------------------------------------------------------------------------

#[test]
fn unknown_keys_comments_and_bare_lines_are_preserved_and_never_override_settings() {
    let ini = "\
# leading comment
lang_gui=0
gamepath=D:\\Anno 1800
my_lang=french
some bare line
xmllint_options=--encode UTF-8
<users>
Alice=1400001000
</users>
trailing_bare_path
";
    let parsed = Settings::parse(ini);
    assert_eq!(parsed.settings.language, Language::English);
    assert_eq!(parsed.settings.game_path, PathBuf::from(r"D:\Anno 1800"));
    assert_eq!(parsed.settings.game_language.as_str(), "german");
    assert_eq!(parsed.settings.xmllint_options, "--encode UTF-8");
    assert_eq!(
        parsed.settings.users,
        vec![
            UserBaseGuid::new("Alice", 1_400_001_000),
            UserBaseGuid::new("Pogobuckel", 1_400_000_000),
        ]
    );
    assert!(parsed.warnings.is_empty(), "{:?}", parsed.warnings);
    assert_eq!(parsed.keys_loaded, 3);
    assert_eq!(parsed.unknown_keys, 1);
    assert_eq!(parsed.users_loaded, 1);
    assert_eq!(
        parsed.settings.extra_lines,
        vec![
            "# leading comment".to_owned(),
            "my_lang=french".to_owned(),
            "some bare line".to_owned(),
            "trailing_bare_path".to_owned(),
        ]
    );

    // The dead INILOAD trailing-line assignment (55248–55249) must not
    // overwrite gamepath.
    let rendered = parsed.settings.render_ini();
    assert!(rendered.contains("gamepath=D:\\Anno 1800\r\n"));
    assert!(!rendered.contains("gamepath=trailing_bare_path"));
    assert!(rendered.contains(
        "# leading comment\r\nmy_lang=french\r\nsome bare line\r\ntrailing_bare_path\r\n<users>\r\n"
    ));
    // Round-trip through text and back.
    let again = Settings::parse(&rendered);
    assert_eq!(again.settings.extra_lines, parsed.settings.extra_lines);
    assert_eq!(again.settings.users, parsed.settings.users);
    assert_eq!(again.settings.game_path, parsed.settings.game_path);
}

#[test]
fn key_matching_is_case_insensitive_but_exact_and_values_keep_equals_signs() {
    let ini = "\
GamePath=D:\\Games\\Anno 1800
LANG_GUI=0
user_name=John=Smith
editor=C:\\Program Files\\Editor\\ed.exe
g_debug=TRUE
autoinstall=no
last_product=
xmllint_options=--format --xpath=a=b
not_lang_gui=3
<USERS>
Jane=1400002000
</USERS>
";
    let parsed = Settings::parse(ini);
    assert_eq!(
        parsed.settings.game_path,
        PathBuf::from(r"D:\Games\Anno 1800")
    );
    assert_eq!(parsed.settings.language, Language::English);
    assert_eq!(parsed.settings.user_name, "John=Smith");
    assert_eq!(parsed.settings.editor, r"C:\Program Files\Editor\ed.exe");
    assert!(parsed.settings.debug);
    assert!(!parsed.settings.auto_install);
    assert_eq!(parsed.settings.last_product, "");
    assert_eq!(parsed.settings.xmllint_options, "--format --xpath=a=b");
    // `not_lang_gui=3` is an unknown key, not a `lang_gui` match.
    assert_eq!(
        parsed.settings.extra_lines,
        vec!["not_lang_gui=3".to_owned()]
    );
    assert_eq!(parsed.unknown_keys, 1);
    assert_eq!(parsed.settings.users.len(), 2);
    assert_eq!(
        parsed.settings.users[0],
        UserBaseGuid::new("Jane", 1_400_002_000)
    );
    assert_eq!(
        parsed.settings.users[1],
        UserBaseGuid::new("John=Smith", 1_400_000_000)
    );
    assert!(parsed.warnings.is_empty(), "{:?}", parsed.warnings);

    // Render writes canonical keys and keeps the value with '=' intact.
    let rendered = parsed.settings.render_ini();
    assert!(rendered.contains("gamepath=D:\\Games\\Anno 1800\r\n"));
    assert!(rendered.contains("user_name=John=Smith\r\n"));
    assert!(rendered.contains("xmllint_options=--format --xpath=a=b\r\n"));
    assert!(rendered.contains("John=Smith=1400000000\r\n"));
    assert!(rendered.contains("not_lang_gui=3\r\n"));
    let again = Settings::parse(&rendered);
    assert_eq!(again.settings.user_name, "John=Smith");
    assert_eq!(
        again.settings.extra_lines,
        vec!["not_lang_gui=3".to_owned()]
    );
}

#[test]
fn legacy_lang_gui_de_is_treated_as_german() {
    let parsed = Settings::parse("lang_gui=DE\r\nlang=english\r\n");
    assert_eq!(parsed.settings.language, Language::German);
    assert!(parsed.legacy_lang_gui_de);
    // `lang=english` is still honoured; the legacy value only fixes the UI.
    assert_eq!(parsed.settings.game_language.as_str(), "english");
    assert!(parsed.warnings.is_empty());

    let lower = Settings::parse("lang_gui=de\n");
    assert_eq!(lower.settings.language, Language::German);
    assert!(lower.legacy_lang_gui_de);

    let numeric = Settings::parse("lang_gui=10\n");
    assert_eq!(numeric.settings.language, Language::Taiwanese);
    assert!(!numeric.legacy_lang_gui_de);
}

#[test]
fn malformed_values_fall_back_to_defaults_with_warnings_and_preserve_users() {
    let ini = "\
lang_gui=99
lang=../evil
gamepath=
editor=
appmode=0
screenX=abc
screenY=12
base_guid=1399999999
switch_effect=maybe
desaturate_value=xyz
listview=9
list_font=
user_name=
latest_datafile=
last_product=0010112
scan_anno_mod_folder=off
<users>
bad=notanumber
NoEquals
=1400000000
Zero=0
Good=1400000500
</users>
";
    let parsed = Settings::parse(ini);
    let settings = &parsed.settings;
    // Malformed scalar values keep defaults.
    assert_eq!(settings.language, Language::German);
    assert_eq!(settings.game_language.as_str(), "german");
    assert_eq!(settings.game_path, PathBuf::from(r"C:\Games\Anno 1800"));
    assert_eq!(settings.editor, "notepad.exe");
    assert_eq!(settings.app_mode, AppMode::Product);
    assert_eq!(settings.window_x, -1);
    assert_eq!(settings.window_y, 12);
    assert_eq!(settings.base_guid, 1_400_000_000);
    assert!(!settings.switch_effect);
    assert_eq!(settings.desaturate_value, 0);
    assert_eq!(settings.listview_style, 1);
    assert_eq!(settings.list_font, "Bookman Old Style");
    assert_eq!(settings.user_name, "Pogobuckel");
    assert_eq!(settings.latest_data_file, "data22.rda");
    // Valid non-default values survive.
    assert_eq!(settings.last_product, "0010112");
    assert!(!settings.scan_anno_mod_folder);
    // A valid user mapping is kept; malformed lines are preserved verbatim.
    assert!(
        settings
            .users
            .contains(&UserBaseGuid::new("Good", 1_400_000_500))
    );
    assert!(
        settings
            .users
            .contains(&UserBaseGuid::new("Pogobuckel", 1_400_000_000))
    );
    assert_eq!(
        settings.extra_user_lines,
        vec![
            "bad=notanumber".to_owned(),
            "NoEquals".to_owned(),
            "=1400000000".to_owned(),
            "Zero=0".to_owned(),
        ]
    );
    assert_eq!(parsed.users_loaded, 1);
    assert!(parsed.warnings.len() >= 12, "{:?}", parsed.warnings);
    for needle in [
        "lang_gui",
        "invalid game language",
        "empty gamepath",
        "appmode",
        "screenX",
        "base_guid",
        "switch_effect",
        "desaturate_value",
        "listview",
        "list_font",
        "user_name",
        "latest_datafile",
        "malformed <users> entry",
    ] {
        assert!(
            parsed
                .warnings
                .iter()
                .any(|warning| warning.contains(needle)),
            "missing warning for {needle}: {:?}",
            parsed.warnings
        );
    }
    // Preserved malformed user lines are re-emitted inside the block.
    let rendered = settings.render_ini();
    assert!(rendered.contains(
        "Good=1400000500\r\nPogobuckel=1400000000\r\nbad=notanumber\r\nNoEquals\r\n=1400000000\r\nZero=0\r\n</users>\r\n"
    ));
}

#[test]
fn unterminated_users_block_is_reported_and_kept() {
    let parsed = Settings::parse(
        "user_name=Alice\nbase_guid=1400001000\n<users>\nAlice=1400001000\nBob=1400002000\n",
    );
    assert!(parsed.unterminated_users_block);
    assert!(
        parsed
            .warnings
            .iter()
            .any(|warning| warning.contains("without </users>"))
    );
    assert_eq!(parsed.settings.users.len(), 2);
    assert!(
        parsed
            .settings
            .users
            .contains(&UserBaseGuid::new("Bob", 1_400_002_000))
    );
    let rendered = parsed.settings.render_ini();
    assert!(rendered.ends_with("</users>\r\n"));
}

#[test]
fn users_block_deduplicates_case_insensitively_and_reconciles_current_user() {
    let ini = "\
user_name=bob
base_guid=1400003000
<users>
Bob=1400001000
alice=1400002000
ALICE=1400002500
a=b=1400004000
carol=1400004500
carol=1400004600
</users>
";
    let parsed = Settings::parse(ini);
    let settings = &parsed.settings;
    assert_eq!(parsed.users_loaded, 6);
    // `Bob` canonicalizes the current user name and takes the scalar base
    // GUID; `alice`/`ALICE` collapse to the first spelling with the last
    // GUID; `a=b` is supported; `carol` keeps the last GUID.
    assert_eq!(settings.user_name, "Bob");
    assert_eq!(
        settings.users,
        vec![
            UserBaseGuid::new("Bob", 1_400_003_000),
            UserBaseGuid::new("alice", 1_400_002_500),
            UserBaseGuid::new("a=b", 1_400_004_000),
            UserBaseGuid::new("carol", 1_400_004_600),
        ]
    );
    assert!(parsed.warnings.is_empty(), "{:?}", parsed.warnings);
    let rendered = settings.render_ini();
    let users_block = rendered
        .split_once("<users>\r\n")
        .and_then(|(_, rest)| rest.split_once("</users>"))
        .map(|(block, _)| block)
        .expect("users block");
    assert_eq!(
        users_block,
        "Bob=1400003000\r\nalice=1400002500\r\na=b=1400004000\r\ncarol=1400004600\r\n"
    );
}

#[test]
fn missing_keys_keep_defaults_and_empty_last_guids_are_allowed() {
    let parsed = Settings::parse(
        "last_product=\nlast_farm=\nlast_factory=\nlast_item=\nlast_vehicle=\nlast_public=\n",
    );
    assert_eq!(parsed.settings.last_product, "");
    assert_eq!(parsed.settings.last_public, "");
    assert_eq!(parsed.settings.last_item, "");
    // Everything else is still at its documented default.
    assert_eq!(parsed.settings.base_guid, DEFAULT_BASE_GUID);
    assert_eq!(parsed.settings.user_name, DEFAULT_USER_NAME);
    assert!(parsed.warnings.is_empty(), "{:?}", parsed.warnings);
    let rendered = parsed.settings.render_ini();
    assert!(rendered.contains("last_product=\r\nlast_farm=\r\n"));
}

#[test]
fn duplicate_known_keys_last_one_wins() {
    let parsed =
        Settings::parse("base_guid=1400001000\nbase_guid=1400002000\ng_debug=1\ng_debug=0\n");
    assert_eq!(parsed.settings.base_guid, 1_400_002_000);
    assert!(!parsed.settings.debug);
    assert_eq!(parsed.keys_loaded, 4);
    assert!(parsed.warnings.is_empty());
}

#[test]
fn legacy_5_5_config_migrates_forward_without_losing_extra_keys() {
    let temp = scratch();
    let app = temp.path().join("app");
    fs::create_dir_all(&app).unwrap();
    let legacy = crlf(
        r#"
lang_gui=DE
lang=english
gamepath=D:\Games\Anno 1800
editor=C:\Windows\notepad.exe
appmode=2
screenX=-1
screenY=-1
base_guid=1400001000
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
user_name=Legacy User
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
some_old_option=keep-me
<users>
Pogobuckel=1400000000
Legacy User=1400001000
</users>
"#,
    );
    write_file(&app.join("AssetEditor.ini"), &legacy);

    let load = Settings::load(&app).expect("load legacy config");
    assert!(load.report.existed);
    assert!(load.report.legacy_lang_gui_de);
    assert_eq!(load.settings.language, Language::German);
    assert_eq!(load.settings.game_language.as_str(), "english");
    assert_eq!(load.settings.app_mode, AppMode::Farm);
    assert_eq!(load.settings.user_name, "Legacy User");
    assert_eq!(load.settings.base_guid, 1_400_001_000);
    // Keys that the original never persisted or only read default to true.
    assert!(load.settings.deep_scan);
    assert!(load.settings.intro);
    assert_eq!(
        load.settings.extra_lines,
        vec!["some_old_option=keep-me".to_owned()]
    );
    assert_eq!(
        load.settings.users,
        vec![
            UserBaseGuid::new("Pogobuckel", 1_400_000_000),
            UserBaseGuid::new("Legacy User", 1_400_001_000),
        ]
    );
    assert!(
        load.report.warnings.is_empty(),
        "{:?}",
        load.report.warnings
    );

    let mut settings = load.settings;
    settings.save(&app).expect("save migrated config");
    let saved = decode_text(&fs::read(app.join("AssetEditor.ini")).unwrap()).0;
    assert!(saved.contains("lang_gui=1\r\n"));
    // Default `deepscan`/`intro` values are omitted: the legacy file did not
    // carry them and the original INISAVE never wrote them.
    assert!(!saved.contains("deepscan="));
    assert!(!saved.contains("intro="));
    assert!(saved.contains(
        "xmllint_options=--format --encode ISO-8859-1\r\nsome_old_option=keep-me\r\n<users>\r\n"
    ));
    assert!(saved.contains("Pogobuckel=1400000000\r\nLegacy User=1400001000\r\n</users>\r\n"));
    // Reloading the migrated file is stable and no longer looks legacy.
    let again = Settings::load(&app).expect("reload migrated config");
    assert!(!again.report.legacy_lang_gui_de);
    assert!(
        again.report.warnings.is_empty(),
        "{:?}",
        again.report.warnings
    );
    assert_eq!(again.settings, settings);
    assert_eq!(
        again.settings.extra_lines,
        vec!["some_old_option=keep-me".to_owned()]
    );
}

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

    // The About-dialog branch uses the same validation.
    assert_eq!(lang_valid_settings("1400000000"), plain);
    assert!(lang_valid_settings("14000abc00").error.is_some());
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

#[test]
fn select_anno_path_matches_legacy_return_codes() {
    let temp = scratch();
    let game = game_dir(temp.path());
    let invalid = temp.path().join("invalid-games");
    fs::create_dir_all(&invalid).unwrap();
    let mut settings = Settings::default();

    assert_eq!(
        apply_selected_anno_path(&mut settings, Some(&game)),
        AnnoPathSelection::Accepted
    );
    assert_eq!(settings.game_path, game);
    let accepted_path = settings.game_path.clone();

    assert_eq!(
        apply_selected_anno_path(&mut settings, Some(&invalid)),
        AnnoPathSelection::InvalidFolder
    );
    assert_eq!(settings.game_path, accepted_path);

    assert_eq!(
        apply_selected_anno_path(&mut settings, None),
        AnnoPathSelection::Cancelled
    );
    assert_eq!(
        apply_selected_anno_path(&mut settings, Some(Path::new(""))),
        AnnoPathSelection::Cancelled
    );
    assert_eq!(settings.game_path, accepted_path);

    assert_eq!(AnnoPathSelection::Accepted.legacy_code(), 1);
    assert_eq!(AnnoPathSelection::InvalidFolder.legacy_code(), 0);
    assert_eq!(AnnoPathSelection::Cancelled.legacy_code(), -1);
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
    assert_eq!(
        registry_install_dir(&lookup),
        Some(PathBuf::from(r"E:\Games\Anno 1800"))
    );

    let env =
        |name: &str| -> Option<String> { (name == GAME_PATH_ENV).then(|| "F:/Anno".to_owned()) };
    let resolution = resolve_game_path(&lookup, &env);
    assert_eq!(resolution.path, PathBuf::from(r"F:\Anno"));
    assert_eq!(resolution.source, GamePathSource::Environment);
    assert_eq!(resolution.raw.as_deref(), Some("F:/Anno"));

    let empty_registry = |_: &str, _: &str| -> Option<String> { Some("  ".to_owned()) };
    assert_eq!(registry_install_dir(&empty_registry), None);
    let resolution = resolve_game_path(&empty_registry, &no_env);
    assert_eq!(resolution.path, PathBuf::from(DEFAULT_GAME_PATH));
    assert_eq!(resolution.source, GamePathSource::Default);
    assert_eq!(resolution.raw, None);

    assert_eq!(
        resolve_game_path(&NoRegistry, &no_env).source,
        GamePathSource::Default
    );
    let blank_env = |_: &str| -> Option<String> { Some("   ".to_owned()) };
    assert_eq!(
        resolve_game_path(&NoRegistry, &blank_env).source,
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

    let env = |name: &str| -> Option<String> {
        (name == APP_ROOT_ENV).then(|| temp.path().join("custom-root").display().to_string())
    };
    assert_eq!(
        discover_app_root(&env),
        Some(temp.path().join("custom-root"))
    );
    let no_env = |_: &str| -> Option<String> { None };
    assert!(discover_app_root(&no_env).is_some());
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
    assert!(first_run_due_with_version(&app, APP_VERSION_5_55));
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
    write_welcome_marker(&app, APP_VERSION_5_55).expect("write 5.55 marker");
    assert!(!first_run_due_with_version(&app, APP_VERSION_5_55));
    assert!(first_run_due(&app));

    // A marker edited in a UTF-8/LF editor is still understood.
    write_file(&app.join("no_welcome"), "12.11.2022\ncustom hint\n");
    let marker = read_welcome_marker(&app).expect("UTF-8/LF marker");
    assert_eq!(marker.version, APP_VERSION_5_55);
    assert_eq!(marker.hints, vec!["custom hint".to_owned()]);
    assert!(!first_run_due_with_version(&app, APP_VERSION_5_55));

    // A marker saved by Notepad as UTF-16LE (BOM + units) is also understood.
    let utf16_text = "12.11.2022\r\nutf16 hint\r\n";
    let mut utf16: Vec<u8> = vec![0xFF, 0xFE];
    for unit in utf16_text.encode_utf16() {
        utf16.extend_from_slice(&unit.to_le_bytes());
    }
    write_file(&app.join("no_welcome"), &utf16);
    let marker = read_welcome_marker(&app).expect("UTF-16LE marker");
    assert_eq!(marker.version, APP_VERSION_5_55);
    assert_eq!(marker.hints, vec!["utf16 hint".to_owned()]);
    assert!(!first_run_due_with_version(&app, APP_VERSION_5_55));

    // An empty marker (bad first line) and a missing marker mean first run.
    write_file(&app.join("no_welcome"), "");
    assert!(first_run_due(&app));
    fs::remove_file(app.join("no_welcome")).unwrap();
    assert!(first_run_due(&app));
}

// ---------------------------------------------------------------------------
// Local help: anchors, fallback, targets, toolbar and window state
// ---------------------------------------------------------------------------

fn write_help(app: &Path, directory: &str) {
    write_file(
        &app.join("html").join(directory).join("modtool.htm"),
        "<html><body><a name=\"welcome\"></a></body></html>",
    );
}

/// Collect `name="..."` / `name=...` tokens from the shipped help HTML
/// (case-insensitive, matching the anchors used by the AutoIt INFOBOX calls).
fn html_anchor_names(html: &str) -> HashSet<String> {
    let lower = html.to_ascii_lowercase();
    let mut names = HashSet::new();
    let mut rest = lower.as_str();
    while let Some(position) = rest.find("name=") {
        rest = &rest[position + 5..];
        let stripped = rest.trim_start();
        if let Some(quoted) = stripped.strip_prefix('"')
            && let Some(end) = quoted.find('"')
        {
            names.insert(quoted[..end].to_owned());
            rest = &quoted[end + 1..];
            continue;
        }
        let end = stripped
            .find(|character: char| character.is_whitespace() || character == '>')
            .unwrap_or(0);
        if end > 0 {
            names.insert(stripped[..end].to_owned());
            rest = &stripped[end..];
        } else {
            rest = stripped;
        }
    }
    names
}

#[test]
fn help_anchors_round_trip_and_exist_in_the_shipped_help_html() {
    assert_eq!(HelpAnchor::ALL.len(), 34);
    assert_eq!(HelpAnchor::Settings.as_str(), "settings");
    assert_eq!(HelpAnchor::Region.as_str(), "Region");
    assert_eq!(HelpAnchor::AddGoods.as_str(), "addGoods");
    assert_eq!(HelpAnchor::StartOptions.as_str(), "startoptions");
    assert_eq!(HelpAnchor::Settings.to_string(), "#settings");
    assert_eq!(
        HelpAnchor::from_tag("#settings"),
        Some(HelpAnchor::Settings)
    );
    assert_eq!(HelpAnchor::from_tag("settings"), Some(HelpAnchor::Settings));
    assert_eq!(HelpAnchor::from_tag("#ReGiOn"), Some(HelpAnchor::Region));
    assert_eq!(HelpAnchor::from_tag("addGoods"), Some(HelpAnchor::AddGoods));
    assert_eq!(
        HelpAnchor::from_tag("  #WELCOME "),
        Some(HelpAnchor::Welcome)
    );
    assert_eq!(HelpAnchor::from_tag("#nope"), None);
    assert_eq!(HelpAnchor::from_tag(""), None);
    assert_eq!(ABOUT_HELP_ANCHOR, HelpAnchor::Settings);
    assert_eq!(GLOBAL_HELP_ANCHOR, HelpAnchor::StartOptions);
    assert_eq!(
        ABOUT_HELP_ANCHOR.as_str(),
        "settings",
        "65662 INFOBOX(\"#settings\")"
    );
    let unique: HashSet<&str> = HelpAnchor::ALL
        .iter()
        .map(|anchor| anchor.as_str())
        .collect();
    assert_eq!(unique.len(), HelpAnchor::ALL.len());

    // The shipped HTML must contain every anchor this backend can emit. This
    // is the only evidence that our constants match the real help file.
    let Some(modtool) = distribution_modtool_dir() else {
        eprintln!("distribution ModTool folder not present; skipping HTML anchor check");
        return;
    };
    let html_path = modtool.join("html").join("Ger").join("modtool.htm");
    if !html_path.is_file() {
        eprintln!("shipped help HTML not present; skipping anchor check");
        return;
    }
    let html = decode_text(&fs::read(&html_path).expect("read shipped help HTML")).0;
    let names = html_anchor_names(&html);
    for anchor in HelpAnchor::ALL {
        if anchor == HelpAnchor::TargetList {
            // Known legacy gap: INFOBOX("#targetlist") (73020) points at a
            // bookmark that does not exist in the shipped German help file
            // (IE simply showed the top of the page). The tag is kept so a
            // corrected help file can define it.
            continue;
        }
        let name = anchor.as_str().to_ascii_lowercase();
        assert!(
            names.contains(&name),
            "help anchor {anchor} (#{}) is missing from shipped html/Ger/modtool.htm",
            anchor.as_str()
        );
    }
    assert!(
        !names.contains("targetlist"),
        "if a future help file defines targetlist, remove the legacy-gap exemption"
    );
    // The original created $BTHELPGLOBAL but never wired it; the HTML has a
    // start-options bookmark, which GLOBAL_HELP_ANCHOR now uses.
    assert!(names.contains("startoptions"));
    assert!(!modtool.join("AssetEditor.ini").exists());
    let load = Settings::load(&modtool).expect("load shipped (config-less) distribution");
    assert!(
        !load.report.existed,
        "the shipped distribution has no AssetEditor.ini"
    );
    assert_eq!(load.settings, Settings::default());
}

#[test]
fn help_file_resolution_falls_back_to_german_and_targets_file_urls() {
    let temp = scratch();
    let app = temp.path().join("app");
    write_help(&app, "Ger");

    let german = resolve_help_file(&app, Language::German);
    assert!(german.exists);
    assert!(!german.fallback_to_german);
    assert_eq!(german.path.file_name().unwrap(), "modtool.htm");
    assert_eq!(german.path.parent().unwrap().file_name().unwrap(), "Ger");

    // English is missing: INFOBOX resolves the German page (68270–68272).
    let english = resolve_help_file(&app, Language::English);
    assert!(english.exists);
    assert!(english.fallback_to_german);
    assert_eq!(english.path.parent().unwrap().file_name().unwrap(), "Ger");

    write_help(&app, "Eng");
    let english = resolve_help_file(&app, Language::English);
    assert!(english.exists);
    assert!(!english.fallback_to_german);
    assert_eq!(english.path.parent().unwrap().file_name().unwrap(), "Eng");

    // Missing page in both languages: return a path with exists=false.
    let missing_app = temp.path().join("no-help");
    let missing = resolve_help_file(&missing_app, Language::French);
    assert!(!missing.exists);
    assert!(!missing.fallback_to_german);
    assert_eq!(
        missing.path,
        missing_app.join("html").join("fra").join("modtool.htm")
    );

    // INFOBOX/SHOWFIRSTRUN target: current language, German fallback,
    // fragment and file URL.
    let target = help_target(&app, Language::English, HelpAnchor::Settings);
    assert_eq!(target.anchor, Some(HelpAnchor::Settings));
    assert_eq!(target.tag, "settings");
    assert_eq!(target.fragment().as_deref(), Some("#settings"));
    assert_eq!(target.file.parent().unwrap().file_name().unwrap(), "Eng");
    assert!(target.uri.starts_with("file:///"));
    assert!(
        target.uri.ends_with("/html/Eng/modtool.htm#settings"),
        "{}",
        target.uri
    );

    // Unknown tags are preserved by SHOWHTML-style resolution.
    let custom = help_target_tag(&app, Language::English, "#custom-anchor");
    assert_eq!(custom.anchor, None);
    assert_eq!(custom.tag, "custom-anchor");
    assert!(custom.uri.ends_with("#custom-anchor"));
    let bare = help_target_tag(&app, Language::English, "");
    assert_eq!(bare.tag, "");
    assert_eq!(bare.anchor, None);
    assert_eq!(bare.uri, file_url(&bare.file));
    assert_eq!(bare.fragment(), None);
    let known_by_tag = help_target_tag(&app, Language::English, "AddGoods");
    assert_eq!(known_by_tag.anchor, Some(HelpAnchor::AddGoods));
    assert_eq!(known_by_tag.tag, "addGoods");

    // file_url escapes spaces and '#' and uses forward slashes.
    assert_eq!(
        file_url(Path::new(r"C:\My Tools\Anno #1\modtool.htm")),
        "file:///C:/My%20Tools/Anno%20%231/modtool.htm"
    );
    assert_eq!(file_url(Path::new("/tmp/a b.htm")), "file:///tmp/a%20b.htm");
}

#[test]
fn help_toolbar_commands_mirror_checkhtml() {
    assert_eq!(HELP_NAV_ITEMS.len(), 14);
    assert_eq!(HELP_NAV_ITEMS[0], HelpControl::Product);
    assert_eq!(HELP_NAV_ITEMS[7], HelpControl::Research);
    assert_eq!(HELP_NAV_ITEMS[8], HelpControl::Back);
    assert_eq!(HELP_NAV_ITEMS[13], HelpControl::Exit);
    let labels: Vec<&str> = HELP_NAV_ITEMS
        .iter()
        .map(|control| control.label())
        .collect();
    assert_eq!(
        labels,
        vec![
            "Products",
            "Farms",
            "Factories",
            "Items",
            "Ships",
            "Public",
            "Docklands",
            "Research",
            "<<",
            ">>",
            "Home",
            "Content",
            "Website",
            "Close"
        ]
    );
    for control in HelpControl::ALL {
        assert_eq!(
            HelpControl::from_source_name(control.source_name()),
            Some(control)
        );
        assert_eq!(
            HelpControl::from_source_name(&format!("${}", control.source_name())),
            Some(control)
        );
    }
    assert_eq!(
        HelpControl::from_source_name("idbutton_product"),
        Some(HelpControl::Product)
    );
    assert_eq!(HelpControl::from_source_name("$IDBUTTON_NOPE"), None);

    assert_eq!(
        HelpControl::Content.command(),
        HelpCommand::Navigate {
            anchor: HelpAnchor::Content,
            refresh: true
        }
    );
    assert_eq!(
        HelpControl::Home.command(),
        HelpCommand::Navigate {
            anchor: HelpAnchor::Title,
            refresh: true
        }
    );
    for (control, anchor) in [
        (HelpControl::Product, HelpAnchor::ProductEditor),
        (HelpControl::Farm, HelpAnchor::FarmEditor),
        (HelpControl::Factory, HelpAnchor::FactoryEditor),
        (HelpControl::Item, HelpAnchor::ItemEditor),
        (HelpControl::Ship, HelpAnchor::ShipEditor),
        (HelpControl::Public, HelpAnchor::PublicEditor),
        (HelpControl::Docklands, HelpAnchor::Docklands),
        (HelpControl::Research, HelpAnchor::Research),
    ] {
        assert_eq!(
            control.command(),
            HelpCommand::Navigate {
                anchor,
                refresh: true
            }
        );
    }
    assert_eq!(HelpControl::Back.command(), HelpCommand::Back);
    assert_eq!(HelpControl::Forward.command(), HelpCommand::Forward);
    assert_eq!(HelpControl::Stop.command(), HelpCommand::Stop);
    assert_eq!(HelpControl::Exit.command(), HelpCommand::Hide);
    assert_eq!(
        HelpControl::Videos.command(),
        HelpCommand::OpenUrl(WEBSITE_URL)
    );
    assert_eq!(HelpControl::VideosClose.command(), HelpCommand::Show);
    assert_eq!(website_url(), WEBSITE_URL);
    assert_eq!(
        ONLINE_BUILD_MENU_HELP_URL,
        WEBSITE_URL.to_owned() + "/kopie-von-baumen%C3%BC-probleme"
    );
    // CHECKERROR is an empty IE callback; the replacement is a documented no-op.
    check_error("navigation failed", -1, 0);
}

#[test]
fn help_viewer_models_init_show_inbox_navigation_hide_and_close() {
    let temp = scratch();
    let app = temp.path().join("app");
    write_help(&app, "Ger");
    let mut viewer = HelpViewer::new(app.clone(), Language::English, (100, 50));
    assert!(!viewer.window.open);
    assert!(viewer.current.is_none());

    // INITHTML: centred 640×590 over the 1600×692 main window, open+hidden.
    let window = viewer.init();
    assert_eq!(window.x, 580);
    assert_eq!(window.y, 101);
    assert_eq!(window.width, HELP_WINDOW_WIDTH);
    assert_eq!(window.height, HELP_WINDOW_HEIGHT);
    assert!(viewer.window.open);
    assert!(!viewer.window.visible);

    // INFOBOX("#settings", GUIX + GUIW, GUIY - 80): exclusive, moved.
    let position = inbox_position((100, 50));
    assert_eq!(position, (1700, -30));
    let target = viewer.inbox(HelpAnchor::Settings, Some(position));
    assert_eq!(target.anchor, Some(HelpAnchor::Settings));
    assert_eq!(target.tag, "settings");
    assert!(target.uri.ends_with("#settings"));
    assert_eq!(viewer.window.x, 1700);
    assert_eq!(viewer.window.y, -30);
    assert!(viewer.window.visible);
    assert!(viewer.window.exclusive);
    assert_eq!(viewer.current.as_ref(), Some(&target));

    // HIDEHTML hides but keeps window and current page.
    viewer.hide();
    assert!(!viewer.window.visible);
    assert!(viewer.window.open);
    assert_eq!(viewer.current.as_ref(), Some(&target));

    // SHOWHTML with another anchor and non-exclusive state.
    let welcome = viewer.show(HelpAnchor::Welcome, false, None);
    assert_eq!(welcome.tag, "welcome");
    assert!(viewer.window.visible);
    assert!(!viewer.window.exclusive);
    assert_eq!(viewer.current.as_ref(), Some(&welcome));

    // CHECKHTML toolbar clicks update state; host handles Back/Forward/Stop
    // and the external URL.
    let command = viewer.handle_control(HelpControl::Product);
    assert_eq!(
        command,
        HelpCommand::Navigate {
            anchor: HelpAnchor::ProductEditor,
            refresh: true
        }
    );
    assert_eq!(viewer.current.as_ref().unwrap().tag, "producteditor");
    assert_eq!(viewer.current.as_ref().unwrap().uri, {
        let mut expected = file_url(&app.join("html").join("Ger").join("modtool.htm"));
        expected.push_str("#producteditor");
        expected
    });
    assert_eq!(viewer.handle_control(HelpControl::Back), HelpCommand::Back);
    assert_eq!(
        viewer.handle_control(HelpControl::Forward),
        HelpCommand::Forward
    );
    assert_eq!(viewer.handle_control(HelpControl::Stop), HelpCommand::Stop);
    assert_eq!(
        viewer.handle_control(HelpControl::Videos),
        HelpCommand::OpenUrl(WEBSITE_URL)
    );
    assert_eq!(viewer.handle_control(HelpControl::Exit), HelpCommand::Hide);
    assert!(!viewer.window.visible);
    // Videos-close re-shows the help window (68335–68337).
    assert_eq!(
        viewer.handle_control(HelpControl::VideosClose),
        HelpCommand::Show
    );
    assert!(viewer.window.visible);

    // Unknown and empty arbitrary tags still resolve a local page.
    let custom = viewer.target_tag("#custom-anchor");
    assert_eq!(custom.anchor, None);
    assert_eq!(custom.tag, "custom-anchor");
    assert!(custom.uri.ends_with("#custom-anchor"));
    let bare = viewer.target_tag("");
    assert_eq!(bare.tag, "");
    assert_eq!(bare.anchor, None);
    assert_eq!(bare.uri, file_url(&bare.file));

    // show_tag() is the arbitrary-tag SHOWHTML form: window moved, exclusive
    // cleared, unknown fragment kept verbatim.
    let custom_shown = viewer.show_tag("#custom-show", false, Some((11, 22)));
    assert_eq!(custom_shown.anchor, None);
    assert_eq!(custom_shown.tag, "custom-show");
    assert!(custom_shown.uri.ends_with("#custom-show"));
    assert!(viewer.window.visible);
    assert!(!viewer.window.exclusive);
    assert_eq!((viewer.window.x, viewer.window.y), (11, 22));
    assert_eq!(viewer.current.as_ref(), Some(&custom_shown));

    // Close destroys the window; the next show re-centers it.
    viewer.close();
    assert!(!viewer.window.open);
    assert!(!viewer.window.visible);
    assert!(viewer.current.is_none());
    let title = viewer.show(HelpAnchor::Title, true, None);
    assert_eq!(title.tag, "title");
    assert!(viewer.window.open);
    assert_eq!(viewer.window.x, 580);
    assert_eq!(viewer.window.y, 101);
}

// ---------------------------------------------------------------------------
// GETUSERGUID
// ---------------------------------------------------------------------------

#[test]
fn user_guid_validation_and_next_free_guid() {
    assert_eq!(validate_user_guid_input("1400000000"), Ok(1_400_000_000));
    assert_eq!(validate_user_guid_input("2100000000"), Ok(2_100_000_000));
    assert_eq!(
        validate_user_guid_input("  1400000000  "),
        Ok(1_400_000_000)
    );
    assert_eq!(
        validate_user_guid_input("1399999999"),
        Err(UserGuidInputError::OutOfRange)
    );
    assert_eq!(
        validate_user_guid_input("2100000001"),
        Err(UserGuidInputError::OutOfRange)
    );
    assert_eq!(
        validate_user_guid_input("1400000000.5"),
        Err(UserGuidInputError::NotDecimal)
    );
    assert_eq!(
        validate_user_guid_input("1.4e9"),
        Err(UserGuidInputError::NotDecimal)
    );
    assert_eq!(
        validate_user_guid_input("not-a-guid"),
        Err(UserGuidInputError::NotDecimal)
    );
    assert_eq!(
        validate_user_guid_input("  "),
        Err(UserGuidInputError::Empty)
    );
    assert_eq!(
        validate_user_guid_input("999999999999999999999999"),
        Err(UserGuidInputError::OutOfRange)
    );
    assert_eq!(UserGuidInputError::Empty.to_string(), "empty");

    let used: HashSet<u32> = [1_400_000_000, 1_400_000_001].into_iter().collect();
    assert_eq!(
        next_free_guid(1_400_000_000, |candidate| used.contains(&candidate)),
        Some(1_400_000_002)
    );
    assert_eq!(
        next_free_guid(1_400_000_000, |_| false),
        Some(1_400_000_000)
    );
    // Base below the valid range is clamped so the default is acceptable.
    assert_eq!(next_free_guid(1_000_000_000, |_| false), Some(GUID_MIN));
    // Exhausted at GUID_MAX: the original could offer an invalid GUID.
    assert_eq!(next_free_guid(GUID_MAX, |_| false), Some(GUID_MAX));
    assert_eq!(next_free_guid(GUID_MAX, |_| true), None);
}

#[test]
fn user_guid_prompt_does_not_leak_reservations() {
    let used: HashSet<u32> = [1_400_000_000, 1_400_000_001].into_iter().collect();
    let is_used = |candidate: u32| used.contains(&candidate);

    // Empty default: GETFREEGUID result is shown but not reserved.
    let mut prompt = UserGuidPrompt::open(1_400_000_000, is_used, None);
    assert!(prompt.is_open());
    assert_eq!(prompt.base_guid(), 1_400_000_000);
    assert_eq!(prompt.auto_candidate(), Some(1_400_000_002));
    assert_eq!(prompt.input(), "1400000002");
    assert_eq!(prompt.accepted_guid(), None);
    assert_eq!(prompt.submit(), UserGuidSubmit::Accepted(1_400_000_002));
    assert!(!prompt.is_open());
    assert_eq!(prompt.accepted_guid(), Some(1_400_000_002));
    assert_eq!(prompt.invalid_attempts(), 0);
    // Submitting again is idempotent; input changes are ignored.
    prompt.set_input("1400000999");
    assert_eq!(prompt.input(), "1400000002");
    assert_eq!(prompt.submit(), UserGuidSubmit::Accepted(1_400_000_002));

    // Explicit default ($DEF): no allocation, value shown as-is.
    let mut prompt = UserGuidPrompt::open(1_400_000_000, is_used, Some("1400000500"));
    assert_eq!(prompt.auto_candidate(), None);
    assert_eq!(prompt.input(), "1400000500");
    assert_eq!(prompt.submit(), UserGuidSubmit::Accepted(1_400_000_500));

    // Some("") behaves like None (AutoIt `$DEF = ""`).
    let prompt = UserGuidPrompt::open(1_400_000_000, is_used, Some(""));
    assert_eq!(prompt.auto_candidate(), Some(1_400_000_002));
    assert_eq!(prompt.input(), "1400000002");

    // Invalid input keeps the dialog open, counts the attempt, and can be
    // corrected without leaking anything.
    let mut prompt = UserGuidPrompt::open(1_400_000_000, is_used, None);
    for (input, expected) in [
        ("", UserGuidInputError::Empty),
        ("123", UserGuidInputError::OutOfRange),
        ("14000abc00", UserGuidInputError::NotDecimal),
        ("2100000001", UserGuidInputError::OutOfRange),
    ] {
        prompt.set_input(input);
        assert_eq!(prompt.submit(), UserGuidSubmit::Invalid(expected));
        assert!(prompt.is_open());
        assert_eq!(prompt.input(), input);
    }
    assert_eq!(prompt.invalid_attempts(), 4);
    prompt.set_input("1400000777");
    assert_eq!(prompt.submit(), UserGuidSubmit::Accepted(1_400_000_777));
    assert_eq!(prompt.invalid_attempts(), 4);

    // Cancel returns the unused candidate and closes the prompt.
    let mut prompt = UserGuidPrompt::open(1_400_000_000, is_used, None);
    let cancel = prompt.cancel();
    assert_eq!(cancel.released_candidate, Some(1_400_000_002));
    assert!(!prompt.is_open());
    assert_eq!(prompt.accepted_guid(), None);
    assert_eq!(
        prompt.submit(),
        UserGuidSubmit::Invalid(UserGuidInputError::Empty)
    );
    // The used set was never mutated by opening or cancelling.
    assert_eq!(used.len(), 2);

    // Exhausted range: no auto candidate; empty input is invalid.
    let mut prompt = UserGuidPrompt::open(GUID_MAX, |_| true, None);
    assert_eq!(prompt.auto_candidate(), None);
    assert_eq!(prompt.input(), "");
    assert_eq!(
        prompt.submit(),
        UserGuidSubmit::Invalid(UserGuidInputError::Empty)
    );
}

// ---------------------------------------------------------------------------
// ASKAUTOINSTALL
// ---------------------------------------------------------------------------

#[test]
fn auto_install_decision_never_installs_after_a_declined_prompt() {
    let mut settings = Settings::default();
    assert!(settings.auto_install);
    let called = Cell::new(false);
    let decision = ask_auto_install(&settings, |question| {
        called.set(true);
        assert_eq!(question, AUTO_INSTALL_QUESTION);
        false
    });
    assert!(decision.install);
    assert!(!decision.prompted);
    assert_eq!(decision.install_flag, 1);
    assert!(!called.get(), "auto-install must not ask");

    settings.auto_install = false;
    let decision = ask_auto_install(&settings, |question| {
        called.set(true);
        assert_eq!(question, "Install MOD?");
        true
    });
    assert!(called.get());
    assert!(decision.install);
    assert!(decision.prompted);
    assert_eq!(decision.install_flag, 1);

    let declined = ask_auto_install(&settings, |_| false);
    assert!(!declined.install);
    assert!(declined.prompted);
    assert_eq!(declined.install_flag, 0, "decline clears a stale flag");

    // Two-phase helper: explicit answers match the closure flow.
    assert_eq!(
        resolve_auto_install(&Settings::default(), Some(false)),
        AutoInstallDecision {
            install: true,
            prompted: false,
            install_flag: 1
        }
    );
    assert_eq!(
        resolve_auto_install(&settings, Some(true)),
        AutoInstallDecision {
            install: true,
            prompted: true,
            install_flag: 1
        }
    );
    assert_eq!(
        resolve_auto_install(&settings, Some(false)),
        AutoInstallDecision {
            install: false,
            prompted: true,
            install_flag: 0
        }
    );
    assert_eq!(
        resolve_auto_install(&settings, None),
        AutoInstallDecision {
            install: false,
            prompted: true,
            install_flag: 0
        }
    );
    assert_eq!(AUTO_INSTALL_QUESTION, "Install MOD?");
}

// ---------------------------------------------------------------------------
// EXITAPP / RELOADAPP / app_running
// ---------------------------------------------------------------------------

#[test]
fn exit_and_restart_plans_save_config_remove_marker_and_honour_use_cache() {
    let temp = scratch();
    let app = temp.path().join("app");
    fs::create_dir_all(&app).unwrap();
    let mut settings = Settings::default();

    let marker = mark_app_running(&app).expect("mark running");
    assert_eq!(marker, app.join("Temp").join("app_running"));
    assert!(app_running_marker_present(&app));
    assert_eq!(fs::read(&marker).unwrap(), APP_RUNNING_CONTENT.as_bytes());
    // Observed original `Temp/app_running` is exactly 16 ASCII bytes.
    let observed = b"app is running\r\n";
    assert_eq!(observed.len(), 16);
    assert_eq!(fs::read(&marker).unwrap(), observed);

    settings.user_name = "Alice".to_owned();
    settings.users = vec![UserBaseGuid::new("Alice", settings.base_guid)];
    let plan = prepare_exit(&mut settings, &app).expect("prepare exit");
    assert!(plan.write_caches, "use_cache defaults to 1");
    assert!(plan.running_marker_removed);
    assert!(plan.gui_cleanup_required);
    assert_eq!(plan.settings_path, app.join("AssetEditor.ini"));
    assert!(!app_running_marker_present(&app));
    let load = Settings::load(&app).expect("load after exit");
    assert_eq!(load.settings.user_name, "Alice");

    // use_cache=0 must be honoured (the original hard-coded "1").
    settings.use_cache = false;
    mark_app_running(&app).unwrap();
    let plan = prepare_exit(&mut settings, &app).expect("prepare exit without cache");
    assert!(!plan.write_caches);
    assert!(plan.running_marker_removed);
    let load = Settings::load(&app).expect("load after exit");
    assert!(!load.settings.use_cache);

    // RELOADAPP: save + marker removal + cache request (the original skipped
    // CACHEFILES entirely and launched AssetEditor.exe).
    settings.use_cache = true;
    settings.base_guid = 1_400_001_000;
    settings.normalize_users();
    mark_app_running(&app).unwrap();
    let plan = prepare_restart(&mut settings, &app).expect("prepare restart");
    assert!(plan.write_caches);
    assert!(plan.running_marker_removed);
    assert_eq!(plan.settings_path, app.join("AssetEditor.ini"));
    assert!(!app_running_marker_present(&app));
    let load = Settings::load(&app).expect("load after restart");
    assert_eq!(load.settings.base_guid, 1_400_001_000);
    assert_eq!(
        load.settings.users,
        vec![UserBaseGuid::new("Alice", 1_400_001_000)]
    );

    // No crash marker present: nothing to remove, still successful.
    let plan = prepare_restart(&mut settings, &app).expect("prepare restart");
    assert!(!plan.running_marker_removed);
    assert!(!app_running_marker_present(&app));
}

// ---------------------------------------------------------------------------
// Intro mod: INSTALLINTRO / UNINSTALLINTRO
// ---------------------------------------------------------------------------

#[test]
fn intro_install_repairs_partial_copies_and_uninstall_removes_video() {
    let temp = scratch();
    let app = app_with_intro(temp.path());
    let game = game_dir(temp.path());
    // A stale disabled copy is removed on install.
    write_file(
        &game.join("mods").join("_ModToolLogo").join("stale.txt"),
        "stale",
    );

    let settings = Settings::default();
    assert!(settings.intro);
    let outcome = apply_intro_setting(&settings, &app, &game).expect("install intro");
    assert_eq!(outcome.action, IntroAction::Install);
    assert!(outcome.copied);
    assert_eq!(outcome.installed_dir, game.join("mods").join("ModToolLogo"));
    assert!(
        outcome
            .removed
            .contains(&game.join("mods").join("_ModToolLogo"))
    );
    assert!(!game.join("mods").join("_ModToolLogo").exists());
    assert!(intro_installed(&game));
    assert_eq!(
        fs::read(game.join("mods/ModToolLogo/data/ui/video/intro_vid.bik")).unwrap(),
        b"bik"
    );
    assert_eq!(
        fs::read(game.join("mods/ModToolLogo/data/config/export/main/asset/assets.xml")).unwrap(),
        b"<ModOps/>"
    );

    // Fully installed: idempotent, nothing copied or removed.
    let outcome = install_intro(&app, &game).expect("reinstall");
    assert!(!outcome.copied);
    assert!(outcome.removed.is_empty());

    // A missing video is repaired even though assets.xml exists (the original
    // only checked assets.xml and left the broken copy in place).
    fs::remove_file(game.join("mods/ModToolLogo/data/ui/video/intro_vid.bik")).unwrap();
    assert!(!intro_installed(&game));
    let outcome = install_intro(&app, &game).expect("repair");
    assert!(outcome.copied);
    assert!(intro_installed(&game));

    // Uninstall removes both mod folders and the game-root intro video.
    write_file(&game.join("data/ui/video/intro_vid.bik"), b"game-video");
    write_file(&game.join("mods/_ModToolLogo/x.txt"), "x");
    let outcome = uninstall_intro(&game).expect("uninstall");
    assert_eq!(outcome.action, IntroAction::Uninstall);
    assert!(outcome.video_removed);
    assert!(!outcome.copied);
    assert!(
        outcome
            .removed
            .contains(&game.join("data/ui/video/intro_vid.bik"))
    );
    assert!(!game.join("mods/ModToolLogo").exists());
    assert!(!game.join("mods/_ModToolLogo").exists());
    assert!(!game.join("data/ui/video/intro_vid.bik").exists());
    assert!(!intro_installed(&game));
    // A second uninstall is a clean no-op.
    let outcome = uninstall_intro(&game).expect("uninstall again");
    assert!(outcome.removed.is_empty());
    assert!(!outcome.video_removed);

    // set_intro persists the flag only after a successful file operation.
    let mut settings = Settings::default();
    let game2 = game_dir(&temp.path().join("second"));
    write_file(&game2.join("data/ui/video/intro_vid.bik"), b"old");
    let outcome = set_intro(&mut settings, &app, &game2, false).expect("disable intro");
    assert_eq!(outcome.action, IntroAction::Uninstall);
    assert!(!settings.intro);
    assert!(!game2.join("data/ui/video/intro_vid.bik").exists());
    let outcome = set_intro(&mut settings, &app, &game2, true).expect("enable intro");
    assert_eq!(outcome.action, IntroAction::Install);
    assert!(settings.intro);
    assert!(intro_installed(&game2));
    // Startup follows the persisted flag.
    let outcome = apply_intro_setting(&settings, &app, &game2).expect("startup intro");
    assert_eq!(outcome.action, IntroAction::Install);

    // `intro=0` round-trips (the original never saved the preference).
    settings.intro = false;
    settings.save(temp.path()).expect("save intro=false");
    assert!(
        fs::read_to_string(temp.path().join("AssetEditor.ini"))
            .unwrap()
            .contains("intro=0\r\n")
    );
    let load = Settings::load(temp.path()).expect("reload intro=false");
    assert!(!load.settings.intro);
    assert_eq!(
        apply_intro_setting(&load.settings, &app, &game2)
            .expect("startup without intro")
            .action,
        IntroAction::Uninstall
    );
    assert!(!intro_installed(&game2));

    // Missing/incomplete source is a structured error; a failed set_intro
    // leaves the flag untouched.
    let empty_app = temp.path().join("empty-app");
    fs::create_dir_all(&empty_app).unwrap();
    let error = install_intro(&empty_app, &game2).expect_err("missing source dir");
    assert!(matches!(error, SettingsError::IntroSourceMissing(_)));
    let partial_app = temp.path().join("partial-app");
    write_file(
        &partial_app.join("res/ModToolLogo/data/config/export/main/asset/assets.xml"),
        "<ModOps/>",
    );
    let error = install_intro(&partial_app, &game2).expect_err("missing source video");
    match error {
        SettingsError::IntroSourceMissing(path) => {
            assert!(path.ends_with("data/ui/video/intro_vid.bik"));
        }
        other => panic!("unexpected error: {other}"),
    }
    let mut settings = Settings::default();
    let error = set_intro(&mut settings, &empty_app, &game2, true).expect_err("cannot enable");
    assert!(matches!(error, SettingsError::IntroSourceMissing(_)));
    assert!(settings.intro, "flag unchanged after a failed install");
}

#[test]
fn shipped_intro_source_installs_into_a_temp_game_folder() {
    let Some(modtool) = distribution_modtool_dir() else {
        eprintln!("distribution ModTool folder not present; skipping intro source check");
        return;
    };
    let source_video = modtool.join("res/ModToolLogo/data/ui/video/intro_vid.bik");
    let source_assets = modtool.join("res/ModToolLogo/data/config/export/main/asset/assets.xml");
    if !source_video.is_file() || !source_assets.is_file() {
        eprintln!("shipped intro source incomplete; skipping");
        return;
    }
    let temp = scratch();
    let game = game_dir(temp.path());
    let outcome = install_intro(&modtool, &game).expect("install shipped intro");
    assert!(outcome.copied);
    assert!(intro_installed(&game));
    let installed_video = game.join("mods/ModToolLogo/data/ui/video/intro_vid.bik");
    let source_len = fs::metadata(&source_video).unwrap().len();
    assert_eq!(fs::metadata(&installed_video).unwrap().len(), source_len);
    assert!(
        source_len > 3_000_000,
        "shipped intro video is ~3.7 MB, got {source_len}"
    );
    let outcome = uninstall_intro(&game).expect("uninstall shipped intro");
    assert!(
        !outcome.video_removed,
        "install never writes the game-root video"
    );
    assert!(!intro_installed(&game));
}

// ---------------------------------------------------------------------------
// Global start options: reset, metadata, save XML
// ---------------------------------------------------------------------------

#[test]
fn reset_global_matches_resetglobal_and_exposes_gui_metadata() {
    let state = reset_global();
    assert_eq!(state, GlobalSwitchState::default());
    assert_eq!(
        state.funds,
        GlobalFunds {
            easy: 75_000,
            medium: 50_000,
            hard: 25_000
        }
    );
    for toggle in GLOBAL_REGION_TOGGLES {
        assert!(!toggle.get(&state), "{toggle:?} must reset to unchecked");
    }
    assert_eq!(
        state.trade_fleet,
        FleetList {
            kind: FleetKind::TradeFleet,
            rows: vec![
                FleetRow::with_cargo(
                    "101121",
                    cargo(&[("1010196", 50), ("1010218", 10), ("1010221", 10)])
                ),
                FleetRow::new("100438"),
                FleetRow::new("100438"),
            ],
        }
    );
    assert_eq!(
        state.war_fleet,
        FleetList {
            kind: FleetKind::WarFleet,
            rows: vec![
                FleetRow::with_cargo(
                    "101121",
                    cargo(&[("1010196", 50), ("1010218", 10), ("1010221", 10)])
                ),
                FleetRow::new("100437"),
                FleetRow::new("100437"),
            ],
        }
    );
    assert_eq!(
        state.one_ship,
        FleetList {
            kind: FleetKind::OneShip,
            rows: vec![FleetRow::with_cargo(
                "101121",
                cargo(&[("1010196", 50), ("1010218", 10), ("1010221", 10)])
            )],
        }
    );
    assert_eq!(
        state.trade_fleet.cargo_string(0).as_deref(),
        Some("1010196;50;1010218;10;1010221;10")
    );
    assert_eq!(state.trade_fleet.cargo_string(1).as_deref(), Some(""));
    assert_eq!(state.trade_fleet.cargo_string(99), None);
    assert_eq!(
        state.cargo_editor_for(FleetKind::TradeFleet, 0),
        Some(CargoEditor::from_cargo(&cargo(&[
            ("1010196", 50),
            ("1010218", 10),
            ("1010221", 10)
        ])))
    );

    // Labels, defaults and window metadata for the GUI (65044–65471).
    assert_eq!(GLOBAL_TITLE, "Start options");
    assert_eq!(GLOBAL_FUNDS_GROUP_LABEL, "Starting funds");
    assert_eq!(GLOBAL_REMOVE_RIVERS_GROUP_LABEL, "Remove rivers");
    assert_eq!(GLOBAL_ENABLE_REGIONS_GROUP_LABEL, "Enable regions");
    assert_eq!(GLOBAL_CARGO_LABEL, "Cargo");
    assert_eq!(GLOBAL_MAINTENANCE_LABEL, "Fleet maintenance");
    assert_eq!(GLOBAL_BUTTON_LABELS, ["Reset", "Save", "Close"]);
    assert_eq!(
        GLOBAL_SHIP_BUTTON_TOOLTIPS,
        [
            "Add ship",
            "Delete selected",
            "Double selected",
            "Toggle fleet"
        ]
    );
    assert_eq!(GLOBAL_RESET_CONFIRM, "Are you sure?");
    assert_eq!(GLOBAL_SAVING_STATUS, "Saving...");
    assert_eq!(GLOBAL_SUCCESS_STATUS, "Success.");
    assert_eq!((GLOBAL_WINDOW_WIDTH, GLOBAL_WINDOW_HEIGHT), (640, 460));
    assert_eq!(GLOBAL_CARGO_SLOTS, 8);
    assert_eq!(GLOBAL_DEFAULT_MAX_SLOT, 50);
    assert_eq!(
        GLOBAL_FUND_FIELDS
            .iter()
            .map(|field| (field.kind, field.label, field.default_value))
            .collect::<Vec<_>>(),
        vec![
            (FundKind::Easy, "Easy", 75_000),
            (FundKind::Medium, "Medium", 50_000),
            (FundKind::Hard, "Hard", 25_000),
        ]
    );
    assert_eq!(
        GLOBAL_REGION_TOGGLES
            .iter()
            .map(|toggle| (toggle.label(), toggle.group_label()))
            .collect::<Vec<_>>(),
        vec![
            ("Old World", "Remove rivers"),
            ("New World", "Remove rivers"),
            ("New World", "Enable regions"),
            ("Trelawney", "Enable regions"),
            ("Arctic", "Enable regions"),
            ("Enbesa", "Enable regions"),
        ]
    );
    assert_eq!(
        FleetKind::ALL,
        [
            FleetKind::TradeFleet,
            FleetKind::WarFleet,
            FleetKind::OneShip
        ]
    );
    assert_eq!(
        FleetKind::ALL
            .iter()
            .map(|kind| (kind.index(), kind.asset_name(), kind.label()))
            .collect::<Vec<_>>(),
        vec![
            (0, "TradeFleet", "Trade fleet"),
            (1, "WarFleet", "War fleet"),
            (2, "OneShip", "Flagship"),
        ]
    );

    // Region toggle get/set helpers.
    let mut state = reset_global();
    for toggle in GLOBAL_REGION_TOGGLES {
        toggle.set(&mut state, true);
    }
    assert!(state.remove_northern);
    assert!(state.remove_southern);
    assert!(state.enable_new_world);
    assert!(state.enable_trelawney);
    assert!(state.enable_arctic);
    assert!(state.enable_africa);
    for toggle in GLOBAL_REGION_TOGGLES {
        assert!(toggle.get(&state));
        toggle.set(&mut state, false);
        assert!(!toggle.get(&state));
    }
    state.funds = GlobalFunds {
        easy: 1,
        medium: 2,
        hard: 3,
    };
    state.reset();
    assert_eq!(state, reset_global());
}

/// Expected `BEAUTIFYXML` bytes for [`reset_global`] (probed against .NET
/// Framework `XmlDocument.Load`/`Save`: `<?xml version="1.0"?>`, CRLF, two
/// spaces, no BOM, `<Ships />`-style empty tags, no trailing newline).
fn expected_default_global_xml() -> String {
    crlf(
        r#"
<?xml version="1.0"?>
<ModOps>
  <ModOp Type="replace" GUID="2002450" Path="/Values/DifficultySettings/StartCredits/Plenty/StartProducts/Item">
    <Item>
      <MetaProduct>1010017</MetaProduct>
      <amount>75000</amount>
    </Item>
  </ModOp>
  <ModOp Type="replace" GUID="2002450" Path="/Values/DifficultySettings/StartCredits/Medium/StartProducts/Item">
    <Item>
      <MetaProduct>1010017</MetaProduct>
      <amount>50000</amount>
    </Item>
  </ModOp>
  <ModOp Type="replace" GUID="2002450" Path="/Values/DifficultySettings/StartCredits/Spare/StartProducts/Item">
    <Item>
      <MetaProduct>1010017</MetaProduct>
      <amount>25000</amount>
    </Item>
  </ModOp>
  <ModOp Type="replace" GUID="2002450" Path="/Values/DifficultySettings/StartShips/TradeFleet/Ships">
    <Ships>
      <Item>
        <Ship>101121</Ship>
        <ShipLoad>
          <Item>
            <Product>1010196</Product>
            <Amount>50</Amount>
          </Item>
          <Item>
            <Product>1010218</Product>
            <Amount>10</Amount>
          </Item>
          <Item>
            <Product>1010221</Product>
            <Amount>10</Amount>
          </Item>
        </ShipLoad>
      </Item>
      <Item>
        <Ship>100438</Ship>
      </Item>
      <Item>
        <Ship>100438</Ship>
      </Item>
    </Ships>
  </ModOp>
  <ModOp Type="replace" GUID="2002450" Path="/Values/DifficultySettings/StartShips/WarFleet/Ships">
    <Ships>
      <Item>
        <Ship>101121</Ship>
        <ShipLoad>
          <Item>
            <Product>1010196</Product>
            <Amount>50</Amount>
          </Item>
          <Item>
            <Product>1010218</Product>
            <Amount>10</Amount>
          </Item>
          <Item>
            <Product>1010221</Product>
            <Amount>10</Amount>
          </Item>
        </ShipLoad>
      </Item>
      <Item>
        <Ship>100437</Ship>
      </Item>
      <Item>
        <Ship>100437</Ship>
      </Item>
    </Ships>
  </ModOp>
  <ModOp Type="replace" GUID="2002450" Path="/Values/DifficultySettings/StartShips/OneShip/Ships">
    <Ships>
      <Item>
        <Ship>101121</Ship>
        <ShipLoad>
          <Item>
            <Product>1010196</Product>
            <Amount>50</Amount>
          </Item>
          <Item>
            <Product>1010218</Product>
            <Amount>10</Amount>
          </Item>
          <Item>
            <Product>1010221</Product>
            <Amount>10</Amount>
          </Item>
        </ShipLoad>
      </Item>
    </Ships>
  </ModOp>
</ModOps>"#,
    )
}

#[test]
fn global_save_writes_beautified_xml_tag_and_default_round_trip() {
    let temp = scratch();
    let game = game_dir(temp.path());
    let state = reset_global();
    let expected = expected_default_global_xml();
    assert_eq!(state.to_modops_xml(), expected);
    assert!(!expected.ends_with('\n'));
    assert!(expected.starts_with("<?xml version=\"1.0\"?>\r\n<ModOps>\r\n"));
    assert!(!expected.starts_with('\u{feff}'));

    let outcome = state.write_mod(&game, true).expect("write start mod");
    assert_eq!(outcome.dir, game.join("mods").join("_0GlobalStart"));
    assert_eq!(outcome.tag_path, outcome.dir.join("modtool.tag"));
    assert_eq!(
        outcome.assets_path,
        outcome.dir.join("data/config/export/main/asset/assets.xml")
    );
    assert_eq!(outcome.xml_bytes, expected.len());
    assert_eq!(
        fs::read(&outcome.tag_path).unwrap(),
        GLOBAL_START_TAG.as_bytes()
    );
    assert_eq!(GLOBAL_START_TAG, "[ModTool]\r\nStartOptions\r\n");
    assert_eq!(fs::read(&outcome.assets_path).unwrap(), expected.as_bytes());

    // The generated document is valid input for the tolerant DOM.
    let bytes = fs::read(&outcome.assets_path).unwrap();
    let document = Document::parse_bytes(&bytes).expect("parse generated XML");
    assert!(document.is_well_formed());

    // No temporary files left next to the tag/assets.
    let leftovers: Vec<_> = fs::read_dir(&outcome.dir)
        .unwrap()
        .filter_map(Result::ok)
        .filter(|entry| entry.file_name().to_string_lossy().ends_with(".tmp"))
        .collect();
    assert!(leftovers.is_empty());

    // Reload with the same sorter prefix reproduces the state.
    let load = load_global_start(&game, true);
    assert!(load.loaded);
    assert_eq!(load.max_slot, 50);
    assert!(load.warnings.is_empty(), "{:?}", load.warnings);
    assert_eq!(load.state, state);
    assert_eq!(load.path, outcome.assets_path);

    // SORTER(): without modtool_first the folder has no underscore.
    let outcome = state.write_mod(&game, false).expect("write unprefixed");
    assert_eq!(outcome.dir, game.join("mods").join("0GlobalStart"));
    let load = load_global_start(&game, false);
    assert!(load.loaded);
    assert_eq!(load.state, state);
}

#[test]
fn global_save_encodes_toggles_islands_fleets_and_merges_duplicate_cargo() {
    let temp = scratch();
    let game = game_dir(temp.path());
    let mut state = reset_global();
    state.funds = GlobalFunds {
        easy: 0,
        medium: 123_456,
        hard: 7_890,
    };
    for toggle in GLOBAL_REGION_TOGGLES {
        toggle.set(&mut state, true);
    }
    state.trade_fleet.rows = vec![
        FleetRow::with_cargo(
            "101121",
            cargo(&[
                ("1010196", 10),
                ("1010218", 5),
                ("1010196", 3),
                ("bad", 9),
                ("1010221", 0),
            ]),
        ),
        FleetRow::new("100438"),
    ];
    state.war_fleet.rows = vec![FleetRow::new("100437")];
    state.one_ship.rows = Vec::new();

    let xml = state.to_modops_xml();
    // Creation order of CREATEGLOBALGUI: funds, Africa/NewWorld/Trelawney/
    // Arctic, remove north/south, southern island adds, fleets.
    let order = [
        "StartCredits/Plenty/StartProducts/Item",
        "StartCredits/Medium/StartProducts/Item",
        "StartCredits/Spare/StartProducts/Item",
        "GUID=\"112132\"",
        "GUID=\"180025\"",
        "GUID=\"110934\"",
        "GUID=\"180045\"",
        "GUID=\"141652,141643",
        "GUID=\"142078,142000",
        "GUID=\"140393\"",
        "GUID=\"140401\"",
        "GUID=\"140394\"",
        "GUID=\"141000\"",
        "StartShips/TradeFleet/Ships",
        "StartShips/WarFleet/Ships",
        "StartShips/OneShip/Ships",
    ];
    let mut last = 0usize;
    for needle in order {
        let position = xml
            .find(needle)
            .unwrap_or_else(|| panic!("missing {needle} in generated XML"));
        assert!(position >= last, "{needle} is out of order");
        last = position;
    }
    assert!(xml.contains("<amount>0</amount>"));
    assert!(xml.contains("<amount>123456</amount>"));
    assert!(xml.contains("<amount>7890</amount>"));

    // Replace-lock toggles target the paths from 65375–65394.
    assert!(xml.contains(
        "<ModOp Type=\"add\" GUID=\"112132\" Path=\"/Values/Locked\">\r\n    <DefaultLockedState>0</DefaultLockedState>\r\n  </ModOp>\r\n"
    ));
    assert!(xml.contains(
        "<ModOp Type=\"add\" GUID=\"180025\" Path=\"/Values/Locked\">\r\n    <DefaultLockedState>0</DefaultLockedState>\r\n  </ModOp>\r\n"
    ));
    assert!(xml.contains(
        "<ModOp Type=\"replace\" GUID=\"110934\" Path=\"/Values/Locked/DefaultLockedState\">\r\n    <DefaultLockedState>0</DefaultLockedState>\r\n  </ModOp>\r\n"
    ));
    assert!(xml.contains(
        "<ModOp Type=\"replace\" GUID=\"180045\" Path=\"/Values/Locked/DefaultLockedState\">\r\n    <DefaultLockedState>0</DefaultLockedState>\r\n  </ModOp>\r\n"
    ));

    // Remove-rivers ModOps are empty, self-closing, with the exact GUID list
    // and multi-path string.
    assert!(xml.contains(
        "<ModOp Type=\"remove\" GUID=\"141652,141643,141651,141619,141620,141621,141626,141622,141645,141644,141616,141646,141654,141617,141804,141618,142520,141653,141649,141805,141648,141650,141679,141623\" Path=\"/Values/RandomIsland/IslandRegion | /Values/RandomIsland/IslandDifficulty | /Values/RandomIsland/IslandType\" />\r\n"
    ));
    assert!(xml.contains(
        "<ModOp Type=\"remove\" GUID=\"142078,142000,142001,142002,142003,142004,142005,142006,142007,142158,142130\" Path=\"/Values/RandomIsland/IslandRegion | /Values/RandomIsland/IslandDifficulty | /Values/RandomIsland/IslandType\" />\r\n"
    ));

    // Southern island add ModOps: 9 normal + 2 with AllowedGameType.
    assert!(xml.contains(
        "<ModOp Type=\"add\" GUID=\"140393\" Path=\"/Values/RandomIsland\">\r\n    <IslandRegion>Colony01</IslandRegion>\r\n    <IslandDifficulty>Normal;Hard</IslandDifficulty>\r\n    <IslandType>Normal;Starter</IslandType>\r\n  </ModOp>\r\n"
    ));
    assert!(xml.contains(
        "<ModOp Type=\"add\" GUID=\"140394\" Path=\"/Values/RandomIsland\">\r\n    <IslandRegion>Colony01</IslandRegion>\r\n    <IslandDifficulty>Normal;Hard</IslandDifficulty>\r\n    <IslandType>Normal;Starter</IslandType>\r\n    <AllowedGameType>SandboxSingleplayer;SandboxMultilayer</AllowedGameType>\r\n  </ModOp>\r\n"
    ));
    assert!(xml.contains(
        "<ModOp Type=\"add\" GUID=\"141000\" Path=\"/Values/RandomIsland\">\r\n    <IslandRegion>Colony01</IslandRegion>\r\n    <IslandDifficulty>Normal;Hard</IslandDifficulty>\r\n    <IslandType>Normal;Starter</IslandType>\r\n    <AllowedGameType>SandboxSingleplayer;SandboxMultilayer</AllowedGameType>\r\n  </ModOp>\r\n"
    ));

    // Duplicate cargo is merged (first-seen order, summed amount); invalid
    // product and zero amount are dropped.
    let trade_start = xml.find("StartShips/TradeFleet/Ships").unwrap();
    let trade_end = xml.find("StartShips/WarFleet/Ships").unwrap();
    let trade = &xml[trade_start..trade_end];
    assert!(trade.contains("<Product>1010196</Product>\r\n            <Amount>13</Amount>"));
    assert!(trade.contains("<Product>1010218</Product>\r\n            <Amount>5</Amount>"));
    assert!(!trade.contains("<Product>bad</Product>"));
    assert!(!trade.contains("<Product>1010221</Product>"));
    assert_eq!(trade.matches("<Product>1010196</Product>").count(), 1);

    // A cleared fleet saves as `<Ships />` and reloads empty (the original
    // restored the defaults because `_XMLGETVALUE` returned -1).
    let flagship = &xml[xml.find("StartShips/OneShip/Ships").unwrap()..];
    assert!(flagship.contains("<Ships />"));
    assert!(!flagship.contains("<Item>"));

    let outcome = state
        .write_mod(&game, true)
        .expect("write custom start mod");
    let load = load_global_start(&game, true);
    assert!(load.loaded);
    assert_eq!(load.path, outcome.assets_path);
    assert!(load.warnings.is_empty(), "{:?}", load.warnings);
    assert_eq!(load.state.funds, state.funds);
    for toggle in GLOBAL_REGION_TOGGLES {
        assert!(toggle.get(&load.state), "{toggle:?} did not reload");
    }
    assert_eq!(
        load.state.trade_fleet.rows,
        vec![
            FleetRow::with_cargo("101121", cargo(&[("1010196", 13), ("1010218", 5)])),
            FleetRow::new("100438"),
        ]
    );
    assert_eq!(load.state.war_fleet.rows, vec![FleetRow::new("100437")]);
    assert!(
        load.state.one_ship.rows.is_empty(),
        "an explicitly empty fleet must stay empty"
    );
}

// ---------------------------------------------------------------------------
// UPDATEGLOBALLV cargo editor and list rows
// ---------------------------------------------------------------------------

#[test]
fn cargo_editor_and_update_global_lv_filter_invalid_entries_and_format_pairs() {
    let mut editor = CargoEditor::empty();
    assert!(editor.to_cargo().is_empty());
    assert_eq!(editor.to_cargo_string(), "");
    assert!(editor.set_slot(0, Some(CargoEntry::new("1010196", 50))));
    assert!(editor.set_slot(2, Some(CargoEntry::new("1010218", 10))));
    assert!(editor.set_slot(7, Some(CargoEntry::new("1010221", 7))));
    // Invalid product GUIDs and zero amounts are not stored.
    assert!(editor.set_slot(1, Some(CargoEntry::new("abc", 10))));
    assert_eq!(editor.slot(1), None);
    assert!(editor.set_slot(3, Some(CargoEntry::new("1010221", 0))));
    assert_eq!(editor.slot(3), None);
    assert!(!editor.set_slot(8, None));
    assert!(!editor.clear_slot(99));
    assert_eq!(editor.to_cargo_string(), "1010196;50;1010218;10;1010221;7");
    assert_eq!(update_global_lv(&editor), "1010196;50;1010218;10;1010221;7");
    assert!(editor.clear_slot(2));
    assert_eq!(editor.to_cargo_string(), "1010196;50;1010221;7");
    editor.clear();
    assert_eq!(editor, CargoEditor::default());
    assert_eq!(editor.to_cargo_string(), "");

    // At most eight entries fit the slot array (the original overran it when
    // a row carried more cargo pairs).
    let many: Vec<CargoEntry> = (0..12)
        .map(|index| CargoEntry::new((1_000 + index).to_string(), 10))
        .collect();
    let loaded = CargoEditor::from_cargo(&many);
    assert_eq!(loaded.to_cargo().len(), 8);
    assert_eq!(loaded.slot(0), Some(&CargoEntry::new("1000", 10)));
    assert_eq!(loaded.slot(7), Some(&CargoEntry::new("1007", 10)));

    // Row round-trip.
    let row = FleetRow::with_cargo("101121", cargo(&[("1010196", 50), ("1010218", 10)]));
    let row_editor = CargoEditor::from_row(&row);
    assert_eq!(row_editor.to_cargo_string(), "1010196;50;1010218;10");
    assert_eq!(row.cargo_string(), "1010196;50;1010218;10");

    // parse_cargo_string skips invalid pairs and keeps order and duplicates.
    assert_eq!(
        parse_cargo_string("1010196;50;bad;10;1010218;0;1010221;5;1010196;2;junk"),
        cargo(&[("1010196", 50), ("1010221", 5), ("1010196", 2)])
    );
    assert!(parse_cargo_string("").is_empty());
    assert!(parse_cargo_string("1010196;").is_empty());
    assert_eq!(
        format_cargo_entries(&[
            CargoEntry::new("", 5),
            CargoEntry::new("0", 5),
            CargoEntry::new("1010196", 3),
            CargoEntry::new("1010196", 0),
        ]),
        "1010196;3"
    );
    assert!(!CargoEntry::new("0", 5).is_valid());
    assert!(!CargoEntry::new("1010196", 0).is_valid());
    assert_eq!(
        CargoEntry::new(" 1010196 ", 5).sanitized(),
        Some(("1010196".to_owned(), 5))
    );
}

#[test]
fn update_global_lv_targets_the_selected_list_row_and_empty_editor_clears_it() {
    let mut state = reset_global();
    let mut editor =
        CargoEditor::from_cargo(&cargo(&[("1010196", 50), ("1010218", 10), ("1010221", 10)]));
    assert!(state.update_list_cargo(FleetKind::TradeFleet, 0, &editor));
    assert_eq!(
        state.trade_fleet.cargo_string(0).as_deref(),
        Some("1010196;50;1010218;10;1010221;10")
    );

    editor.set_slot(1, Some(CargoEntry::new("1010300", 20)));
    editor.clear_slot(2);
    assert!(state.update_list_cargo(FleetKind::TradeFleet, 0, &editor));
    assert_eq!(
        state.trade_fleet.cargo_string(0).as_deref(),
        Some("1010196;50;1010300;20")
    );

    // Editing another fleet/row does not disturb the first row.
    assert!(state.update_list_cargo(
        FleetKind::WarFleet,
        1,
        &CargoEditor::from_cargo(&cargo(&[("1010218", 5)]))
    ));
    assert_eq!(
        state.war_fleet.cargo_string(1).as_deref(),
        Some("1010218;5")
    );
    assert_eq!(
        state.trade_fleet.cargo_string(0).as_deref(),
        Some("1010196;50;1010300;20")
    );

    // An empty editor clears the selected row's cargo.
    assert!(state.update_list_cargo(FleetKind::TradeFleet, 0, &CargoEditor::empty()));
    assert_eq!(state.trade_fleet.cargo_string(0).as_deref(), Some(""));

    // Out-of-range rows are rejected without changes.
    assert!(!state.update_list_cargo(FleetKind::TradeFleet, 99, &editor));
    assert_eq!(state.cargo_editor_for(FleetKind::OneShip, 9), None);

    // Selecting a row offers its cargo in the editor.
    let selected = state
        .cargo_editor_for(FleetKind::WarFleet, 1)
        .expect("row 1");
    assert_eq!(selected.to_cargo_string(), "1010218;5");
    assert_eq!(
        state
            .cargo_editor_for(FleetKind::OneShip, 0)
            .expect("flagship")
            .to_cargo_string(),
        "1010196;50;1010218;10;1010221;10"
    );
}

// ---------------------------------------------------------------------------
// UPDATEGLOBAL / MAXSLOT / defaults and malformed data
// ---------------------------------------------------------------------------

fn write_global_mod(game: &Path, mod_name: &str, xml: &str) {
    write_file(&global_mod_assets_path(game, true, mod_name), xml);
}

fn max_slot_mod(amount: u32) -> String {
    format!(
        "<ModOps><ModOp Type=\"replace\" GUID=\"2002450\" Path=\"/Values/Normal/MaxGoodTransferAmount\"><MaxGoodTransferAmount>{amount}</MaxGoodTransferAmount></ModOp></ModOps>"
    )
}

#[test]
fn update_global_loads_funds_toggles_and_fleets_and_splits_cargo_by_max_slot() {
    let temp = scratch();
    let game = game_dir(temp.path());
    write_global_mod(&game, GLOBAL_SETTINGS_MOD_NAME, &max_slot_mod(80));
    let xml = r#"<?xml version="1.0"?>
<ModOps>
  <ModOp Type="replace" GUID="2002450" Path="/Values/DifficultySettings/StartCredits/Plenty/StartProducts/Item"><Item><MetaProduct>1010017</MetaProduct><amount>100000</amount></Item></ModOp>
  <ModOp Type="replace" GUID="2002450" Path="/Values/DifficultySettings/StartCredits/Medium/StartProducts/Item"><Item><amount>60000</amount></Item></ModOp>
  <ModOp Type="replace" GUID="2002450" Path="/Values/DifficultySettings/StartCredits/Spare/StartProducts/Item"><Item><amount>30000</amount></Item></ModOp>
  <ModOp Type="add" GUID="112132" Path="/Values/Locked"><DefaultLockedState>0</DefaultLockedState></ModOp>
  <ModOp Type="add" GUID="180025" Path="/Values/Locked"><DefaultLockedState>0</DefaultLockedState></ModOp>
  <ModOp Type="replace" GUID="110934" Path="/Values/Locked/DefaultLockedState"><DefaultLockedState>0</DefaultLockedState></ModOp>
  <ModOp Type="replace" GUID="180045" Path="/Values/Locked/DefaultLockedState"><DefaultLockedState>0</DefaultLockedState></ModOp>
  <ModOp Type="remove" GUID="141652,141643" Path="/Values/RandomIsland/IslandRegion | /Values/RandomIsland/IslandDifficulty | /Values/RandomIsland/IslandType" />
  <ModOp Type="replace" GUID="2002450" Path="/Values/DifficultySettings/StartShips/TradeFleet/Ships">
    <Ships>
      <Item>
        <Ship>101121</Ship>
        <ShipLoad>
          <Item><Product>1010196</Product><Amount>170</Amount></Item>
          <Item><Product>1010218</Product><Amount>5</Amount></Item>
        </ShipLoad>
      </Item>
      <Item><Ship>100438</Ship></Item>
    </Ships>
  </ModOp>
  <ModOp Type="replace" GUID="2002450" Path="/Values/DifficultySettings/StartShips/WarFleet/Ships"><Ships /></ModOp>
</ModOps>"#;
    write_global_mod(&game, GLOBAL_START_MOD_NAME, xml);

    assert_eq!(max_good_transfer_amount(&game, true), 80);
    let load = load_global_start(&game, true);
    assert!(load.loaded);
    assert_eq!(load.max_slot, 80);
    assert!(load.warnings.is_empty(), "{:?}", load.warnings);
    assert_eq!(
        load.path,
        global_mod_assets_path(&game, true, GLOBAL_START_MOD_NAME)
    );
    assert_eq!(
        load.state.funds,
        GlobalFunds {
            easy: 100_000,
            medium: 60_000,
            hard: 30_000
        }
    );
    assert!(load.state.remove_northern);
    assert!(!load.state.remove_southern, "no 142078 ModOp");
    assert!(load.state.enable_new_world);
    assert!(load.state.enable_trelawney);
    assert!(load.state.enable_arctic);
    assert!(load.state.enable_africa);
    // 170 with MAXSLOT 80 becomes 80 + 80 + 10 (65013–65017).
    assert_eq!(
        load.state.trade_fleet.rows,
        vec![
            FleetRow::with_cargo(
                "101121",
                cargo(&[
                    ("1010196", 80),
                    ("1010196", 80),
                    ("1010196", 10),
                    ("1010218", 5),
                ])
            ),
            FleetRow::new("100438"),
        ]
    );
    // An explicitly empty `<Ships />` clears the war fleet, while the absent
    // flagship ModOp keeps the RESETGLOBAL default rows.
    assert!(load.state.war_fleet.rows.is_empty());
    assert_eq!(
        load.state.one_ship,
        FleetList::default_for(FleetKind::OneShip)
    );
}

#[test]
fn max_good_transfer_amount_defaults_to_50_for_missing_zero_or_malformed_mods() {
    let temp = scratch();
    let game = game_dir(temp.path());
    assert_eq!(max_good_transfer_amount(&game, true), 50);
    write_global_mod(&game, GLOBAL_SETTINGS_MOD_NAME, &max_slot_mod(0));
    assert_eq!(max_good_transfer_amount(&game, true), 50);
    write_global_mod(&game, GLOBAL_SETTINGS_MOD_NAME, &max_slot_mod(999));
    assert_eq!(max_good_transfer_amount(&game, true), 999);
    write_global_mod(&game, GLOBAL_SETTINGS_MOD_NAME, "<ModOps><ModOp");
    assert_eq!(max_good_transfer_amount(&game, true), 50);
    // A ModOp with the right path but no value falls back to 50.
    write_global_mod(
        &game,
        GLOBAL_SETTINGS_MOD_NAME,
        "<ModOps><ModOp Type=\"replace\" GUID=\"2002450\" Path=\"/Values/Normal/MaxGoodTransferAmount\" /></ModOps>",
    );
    assert_eq!(max_good_transfer_amount(&game, true), 50);
}

#[test]
fn global_load_tolerates_missing_malformed_and_bad_values() {
    let temp = scratch();
    let missing_game = game_dir(&temp.path().join("missing"));
    let load = load_global_start(&missing_game, true);
    assert!(!load.loaded);
    assert_eq!(load.state, reset_global());
    assert!(load.warnings.is_empty());
    assert_eq!(load.max_slot, 50);
    assert_eq!(
        load.path,
        global_mod_assets_path(&missing_game, true, GLOBAL_START_MOD_NAME)
    );

    let broken_game = game_dir(&temp.path().join("broken"));
    write_global_mod(&broken_game, GLOBAL_START_MOD_NAME, "<ModOps><ModOp");
    let load = load_global_start(&broken_game, true);
    assert!(!load.loaded);
    assert_eq!(load.state, reset_global());
    assert_eq!(load.warnings.len(), 1);
    assert!(
        load.warnings[0].contains("not well-formed"),
        "{:?}",
        load.warnings
    );

    let bad_game = game_dir(&temp.path().join("bad"));
    let xml = r#"<ModOps>
  <ModOp Type="replace" GUID="2002450" Path="/Values/DifficultySettings/StartCredits/Plenty/StartProducts/Item"><Item><amount>not-a-number</amount></Item></ModOp>
  <ModOp Type="replace" GUID="2002450" Path="/Values/DifficultySettings/StartCredits/Medium/StartProducts/Item"><Item><amount>-5</amount></Item></ModOp>
  <ModOp Type="add" GUID="180025" Path="/Values/Locked"><DefaultLockedState>0</DefaultLockedState></ModOp>
  <ModOp Type="replace" GUID="2002450" Path="/Values/DifficultySettings/StartShips/TradeFleet/Ships">
    <Ships>
      <Item><Ship /></Item>
      <Item>
        <Ship>101121</Ship>
        <ShipLoad>
          <Item><Product>1010196</Product><Amount>bad</Amount></Item>
          <Item><Product>bad</Product><Amount>10</Amount></Item>
          <Item><Product>1010218</Product><Amount>0</Amount></Item>
          <Item><Product>1010221</Product><Amount>30</Amount></Item>
          <Item><Product>1010300</Product><Amount>999999</Amount></Item>
        </ShipLoad>
      </Item>
    </Ships>
  </ModOp>
  <ModOp Type="replace" GUID="2002450" Path="/Values/DifficultySettings/StartShips/WarFleet/Ships" />
</ModOps>"#;
    write_global_mod(&bad_game, GLOBAL_START_MOD_NAME, xml);
    let load = load_global_start(&bad_game, true);
    assert!(load.loaded);
    assert_eq!(load.state.funds, GlobalFunds::default());
    assert!(load.state.enable_new_world);
    assert!(!load.state.enable_africa);
    assert_eq!(
        load.state.trade_fleet.rows,
        vec![FleetRow::with_cargo("101121", cargo(&[("1010221", 30)]))]
    );
    assert_eq!(
        load.state.war_fleet,
        FleetList::default_for(FleetKind::WarFleet),
        "a fleet ModOp without <Ships> keeps defaults"
    );
    assert_eq!(
        load.state.one_ship,
        FleetList::default_for(FleetKind::OneShip),
        "an absent fleet ModOp keeps defaults"
    );
    assert!(load.warnings.len() >= 8, "{:?}", load.warnings);
    for needle in [
        "invalid starting-funds amount \"not-a-number\"",
        "invalid starting-funds amount \"-5\"",
        "Ships/Item without a Ship GUID",
        "invalid cargo amount \"bad\"",
        "invalid cargo product \"bad\"",
        "invalid cargo product \"1010218\"",
        "exceeds 1024 MAXSLOT chunks",
        "has no <Ships> element",
    ] {
        assert!(
            load.warnings.iter().any(|warning| warning.contains(needle)),
            "missing warning {needle:?} in {:?}",
            load.warnings
        );
    }
}

#[test]
fn update_global_concatenates_multiple_matching_fleet_modops_in_document_order() {
    let temp = scratch();
    let game = game_dir(temp.path());
    let xml = r#"<ModOps>
  <ModOp Type="replace" GUID="2002450" Path="/Values/DifficultySettings/StartShips/TradeFleet/Ships">
    <Ships><Item><Ship>101121</Ship></Item></Ships>
  </ModOp>
  <ModOp Type="replace" GUID="2002450" Path="/Values/DifficultySettings/StartShips/TradeFleet/Ships">
    <Ships><Item><Ship>100438</Ship></Item></Ships>
  </ModOp>
  <ModOp GUID="141652" Path="/Values/RandomIsland" />
</ModOps>"#;
    write_global_mod(&game, GLOBAL_START_MOD_NAME, xml);
    let load = load_global_start(&game, true);
    assert!(load.loaded);
    assert!(load.warnings.is_empty(), "{:?}", load.warnings);
    assert_eq!(
        load.state.trade_fleet.rows,
        vec![FleetRow::new("101121"), FleetRow::new("100438")]
    );
    assert_eq!(
        load.state.war_fleet,
        FleetList::default_for(FleetKind::WarFleet)
    );
    assert_eq!(
        load.state.one_ship,
        FleetList::default_for(FleetKind::OneShip)
    );
    // `//ModOp[contains(@GUID,'141652')]/@Type` needs @Type; a GUID-only
    // ModOp must not tick the "remove Old World" checkbox.
    assert!(!load.state.remove_northern);

    // `update_global` can be applied directly to an already modified state.
    let document = Document::parse(xml).expect("parse fixture");
    let mut state = reset_global();
    state.funds.easy = 1;
    state.enable_africa = true;
    let warnings = update_global(&mut state, &document, 0);
    assert!(warnings.is_empty(), "{warnings:?}");
    // No funds ModOp in this fixture: the custom 1 is left untouched.
    assert_eq!(state.funds.easy, 1);
    // No Africa ModOp: the pre-set flag is not cleared by UPDATEGLOBAL.
    assert!(state.enable_africa);
    assert!(!state.remove_northern);
    assert_eq!(
        state.trade_fleet.rows,
        vec![FleetRow::new("101121"), FleetRow::new("100438")]
    );
}

// ---------------------------------------------------------------------------
// UPDATEMAINTENANCE and the EditorFiles\_tAll asset lookup
// ---------------------------------------------------------------------------

#[test]
fn tall_assets_lookup_is_deterministic_and_reads_maintenance_stack_and_slots() {
    let temp = scratch();
    let app = temp.path().join("app");
    let dir = app.join("EditorFiles").join("_tAll");
    write_file(
        &dir.join("101121 [Trade Ship].xml"),
        "<Asset><Template>Ship</Template><Values><ItemContainer><SlotCount>4</SlotCount></ItemContainer><ShipMaintenance><Maintenance>250</Maintenance></ShipMaintenance></Values></Asset>",
    );
    write_file(
        &dir.join("101121 [Trade Ship _MOD].xml"),
        "<Asset><Template>Ship</Template><Values><ItemContainer><SlotCount>6</SlotCount></ItemContainer><ShipMaintenance><Maintenance>999</Maintenance></ShipMaintenance></Values></Asset>",
    );
    write_file(
        &dir.join("100438 [Ship].xml"),
        "<Asset><Template>Ship</Template><Values><ShipMaintenance><Maintenance>125</Maintenance></ShipMaintenance></Values></Asset>",
    );
    write_file(
        &dir.join("100437 [Ship].xml"),
        "<Asset><Template>Ship</Template><Values><ShipMaintenance><Maintenance>50</Maintenance></ShipMaintenance></Values></Asset>",
    );
    write_file(
        &dir.join("1010196 [Product].xml"),
        "<Asset><Template>Product</Template><Values><Item><MaxStackSize>50</MaxStackSize></Item></Values></Asset>",
    );
    write_file(
        &dir.join("1010196 [Product _MOD].xml"),
        "<Asset><Template>Product</Template><Values><Item><MaxStackSize>25</MaxStackSize></Item></Values></Asset>",
    );
    write_file(
        &dir.join("1200001 [ZeroStack].xml"),
        "<Asset><Values><Item><MaxStackSize>0</MaxStackSize></Item></Values></Asset>",
    );
    write_file(
        &dir.join("555 [NoMaintenance].xml"),
        "<Asset><Values /></Asset>",
    );
    write_file(&dir.join("999 [Broken].xml"), b"\x00\x01\x02not xml");
    write_file(
        &dir.join("1011210 [Other].xml"),
        "<Asset><Values><ShipMaintenance><Maintenance>7</Maintenance></ShipMaintenance></Values></Asset>",
    );

    let assets = TAllAssets::new(&app);
    assert_eq!(assets.dir, dir);
    assert!(!assets.prefer_mods);
    let modified_assets = assets.clone().with_prefer_mods(true);

    // FILENAMEFROMID: plain file wins by default, `_MOD].xml` when preferred.
    let plain = assets.find_asset_file("101121").expect("plain ship file");
    assert_eq!(plain.file_name().unwrap(), "101121 [Trade Ship].xml");
    let modified = modified_assets
        .find_asset_file("101121")
        .expect("modified ship file");
    assert_eq!(
        modified.file_name().unwrap(),
        "101121 [Trade Ship _MOD].xml"
    );
    // GUIDs are normalized like `String(Int($ID))`, so leading zeros work.
    assert_eq!(
        assets
            .find_asset_file("00101121")
            .unwrap()
            .file_name()
            .unwrap(),
        "101121 [Trade Ship].xml"
    );
    // Prefix boundary: `1011210` is a different asset.
    assert_eq!(
        assets
            .find_asset_file("1011210")
            .unwrap()
            .file_name()
            .unwrap(),
        "1011210 [Other].xml"
    );
    assert_eq!(
        assets.find_asset_file("1011210").unwrap(),
        modified_assets.find_asset_file("1011210").unwrap()
    );
    assert!(assets.find_asset_file("10112").is_none());
    assert!(assets.find_asset_file("").is_none());
    assert!(assets.find_asset_file("   ").is_none());
    assert!(assets.find_asset_file("424242").is_none());

    // UPDATEMAINTENANCE reads //ShipMaintenance/Maintenance.
    assert_eq!(assets.ship_maintenance("101121"), Some(250));
    assert_eq!(modified_assets.ship_maintenance("101121"), Some(999));
    assert_eq!(assets.ship_maintenance("100438"), Some(125));
    assert_eq!(assets.ship_maintenance("100437"), Some(50));
    assert_eq!(assets.ship_maintenance("555"), None);
    assert_eq!(assets.ship_maintenance("999"), None);
    assert_eq!(assets.ship_maintenance("424242"), None);

    // Cargo slot lookups used by the cargo editor.
    assert_eq!(assets.item_max_stack_size("1010196"), 50);
    assert_eq!(modified_assets.item_max_stack_size("1010196"), 25);
    assert_eq!(assets.item_max_stack_size("1200001"), 1, "zero means 1");
    assert_eq!(assets.item_max_stack_size("101121"), 1, "missing means 1");
    assert_eq!(assets.item_max_stack_size("999"), 1);
    assert_eq!(assets.item_max_stack_size("424242"), 1);

    assert_eq!(assets.ship_slot_count("101121"), Some(4));
    assert_eq!(modified_assets.ship_slot_count("101121"), Some(6));
    assert_eq!(assets.ship_slot_count("100438"), None);
    assert_eq!(assets.ship_slot_count("999"), None);
    assert_eq!(assets.ship_slot_count("424242"), None);

    // Default fleet rows: 101121 + 100438 + 100438 and 101121 + 100437 x2.
    let state = reset_global();
    assert_eq!(
        state.maintenance(FleetKind::TradeFleet, &assets),
        250 + 125 + 125
    );
    assert_eq!(
        state.maintenance(FleetKind::WarFleet, &assets),
        250 + 50 + 50
    );
    assert_eq!(state.maintenance(FleetKind::OneShip, &assets), 250);
    assert_eq!(
        state.maintenance(FleetKind::TradeFleet, &modified_assets),
        999 + 125 + 125
    );
    assert_eq!(
        state.maintenance(FleetKind::WarFleet, &modified_assets),
        999 + 50 + 50
    );
    assert_eq!(state.maintenance(FleetKind::OneShip, &modified_assets), 999);

    // Direct UPDATEMAINTENANCE: missing lookups contribute 0, GUIDs are
    // trimmed, and the sum saturates instead of overflowing.
    let fleet = FleetList {
        kind: FleetKind::TradeFleet,
        rows: vec![FleetRow::new(" A "), FleetRow::new("B"), FleetRow::new("C")],
    };
    assert_eq!(
        update_maintenance(&fleet, |guid| match guid {
            "A" => Some(10),
            "B" => None,
            "C" => Some(5),
            _ => None,
        }),
        15
    );
    let huge = FleetList {
        kind: FleetKind::OneShip,
        rows: vec![FleetRow::new("A"), FleetRow::new("B")],
    };
    assert_eq!(
        update_maintenance(&huge, |_| Some(u32::MAX)),
        u32::MAX,
        "saturating sum"
    );
    assert_eq!(
        update_maintenance(&FleetList::default_for(FleetKind::OneShip), |_| None),
        0
    );
    let custom_fleet = FleetList {
        kind: FleetKind::OneShip,
        rows: vec![FleetRow::new("101121")],
    };
    let mut state = reset_global();
    state.one_ship = custom_fleet;
    assert_eq!(
        state.maintenance_with(FleetKind::OneShip, |guid| (guid == "101121").then_some(77)),
        77
    );
}

// ---------------------------------------------------------------------------
// CREATEABOUTGUI state helpers
// ---------------------------------------------------------------------------

#[test]
fn about_info_exposes_toggles_users_editor_and_actions() {
    let mut settings = Settings::default();
    let info = AboutInfo::from_settings(&settings);
    assert_eq!(info.version, APP_VERSION);
    assert_eq!(info.version, "24.10.2022");
    assert_eq!(info.user_name, "Pogobuckel");
    assert_eq!(info.base_guid, 1_400_000_000);
    assert!(info.base_guid_valid);
    assert_eq!(info.base_guid_lowest, 1_400_000_000);
    assert_eq!(info.base_guid_highest, 2_100_000_000);
    assert_eq!(
        info.users,
        vec![UserBaseGuid::new("Pogobuckel", 1_400_000_000)]
    );
    assert_eq!(info.user_names(), vec!["Pogobuckel"]);
    assert_eq!(info.editor, "notepad.exe");
    assert_eq!(info.editor_display_name, "notepad.exe");
    assert_eq!(info.toggles.len(), 8);
    let statuses: Vec<(AboutToggle, &str, bool)> = info
        .toggles
        .iter()
        .map(|state| (state.toggle, state.label, state.checked))
        .collect();
    assert_eq!(
        statuses,
        vec![
            (
                AboutToggle::AutoHandleMainFactory,
                "Auto-handle IsMainFactory",
                true
            ),
            (AboutToggle::InstallIntro, "Show ModTool intro", true),
            (
                AboutToggle::ModToolFirst,
                "Rename mods to load them first",
                true
            ),
            (AboutToggle::BackupMods, "Backup mods", false),
            (AboutToggle::AutoInstall, "Auto install mods", true),
            (AboutToggle::ManualGuid, "Manual GUIDs", false),
            (AboutToggle::AutoInstallModels, "Auto install models", false),
            (
                AboutToggle::UseFKeys,
                "Use F1 - F6 to switch editors",
                false
            ),
        ]
    );
    assert_eq!(info.toggle_state(AboutToggle::AutoInstall), Some(true));
    assert_eq!(AboutToggle::AutoInstall.ini_key(), "autoinstall");
    assert_eq!(AboutToggle::InstallIntro.ini_key(), "intro");
    assert_eq!(
        AboutToggle::AutoHandleMainFactory.ini_key(),
        "auto_isMainFactory"
    );
    assert_eq!(AboutToggle::ModToolFirst.ini_key(), "modtool_first");
    assert_eq!(AboutToggle::BackupMods.ini_key(), "backup_mods");
    assert_eq!(AboutToggle::ManualGuid.ini_key(), "manual_guid");
    assert_eq!(
        AboutToggle::AutoInstallModels.ini_key(),
        "autoinstallmodels"
    );
    assert_eq!(AboutToggle::UseFKeys.ini_key(), "use_f_keys");
    assert_eq!(AboutToggle::ALL.len(), 8);

    // Toggling every checkbox changes only its own field.
    for toggle in AboutToggle::ALL {
        let next = !AboutToggle::get(toggle, &settings);
        AboutToggle::set(toggle, &mut settings, next);
    }
    let info = AboutInfo::from_settings(&settings);
    assert_eq!(
        info.toggle_state(AboutToggle::AutoHandleMainFactory),
        Some(false)
    );
    assert_eq!(info.toggle_state(AboutToggle::InstallIntro), Some(false));
    assert_eq!(info.toggle_state(AboutToggle::ModToolFirst), Some(false));
    assert_eq!(info.toggle_state(AboutToggle::BackupMods), Some(true));
    assert_eq!(info.toggle_state(AboutToggle::AutoInstall), Some(false));
    assert_eq!(info.toggle_state(AboutToggle::ManualGuid), Some(true));
    assert_eq!(
        info.toggle_state(AboutToggle::AutoInstallModels),
        Some(true)
    );
    assert_eq!(info.toggle_state(AboutToggle::UseFKeys), Some(true));
    assert!(!settings.auto_handle_main_factory);
    assert!(!settings.intro);
    assert!(!settings.modtool_first);
    assert!(settings.backup_mods);
    assert!(!settings.auto_install);
    assert!(settings.manual_guid);
    assert!(settings.auto_install_models);
    assert!(settings.use_f_keys);

    // Editor path, existence gate and `_PATHSPLIT` label.
    let temp = scratch();
    let editor = temp.path().join("My Editor.exe");
    write_file(&editor, b"exe");
    let mut settings = Settings::default();
    assert!(!settings.set_editor_if_exists(&temp.path().join("missing.exe")));
    assert_eq!(settings.editor, "notepad.exe");
    assert!(settings.set_editor_if_exists(&editor));
    assert_eq!(settings.editor, editor.to_string_lossy());
    assert_eq!(settings.editor_display_name(), "My Editor.exe");
    assert_eq!(
        editor_display_name(r"C:\Tools\Notepad++\notepad++.exe"),
        "notepad++.exe"
    );
    assert_eq!(editor_display_name("notepad.exe"), "notepad.exe");

    // About action metadata (labels, hints, confirmations, ownership).
    assert_eq!(ABOUT_ACTIONS.len(), 8);
    let actions: Vec<AboutAction> = ABOUT_ACTIONS.iter().map(|info| info.action).collect();
    assert_eq!(
        actions,
        vec![
            AboutAction::ReleaseUnusedGuids,
            AboutAction::ClearCache,
            AboutAction::ClearCacheAndModels,
            AboutAction::ReextractData,
            AboutAction::ChooseEditor,
            AboutAction::Website,
            AboutAction::Help,
            AboutAction::Close,
        ]
    );
    let release = about_action_info(AboutAction::ReleaseUnusedGuids);
    assert_eq!(release.label, "Release unused GUIDs");
    assert_eq!(
        release.description,
        "Releasing unused GUIDs happens at program start, but you can force it here at any time."
    );
    assert_eq!(release.confirmation, None);
    assert!(!release.needs_restart);
    assert_eq!(release.execution, AboutExecution::Delegated);
    let clear = about_action_info(AboutAction::ClearCache);
    assert_eq!(clear.label, "Clear cache");
    assert_eq!(
        clear.description,
        "Forces ModTool to rescan your mod collection and re-integrate found mods into the internal library."
    );
    assert_eq!(clear.confirmation, Some("Empty cache, needs restart"));
    assert!(clear.needs_restart);
    assert_eq!(clear.execution, AboutExecution::Backend);
    let clear_models = about_action_info(AboutAction::ClearCacheAndModels);
    assert_eq!(clear_models.label, "Clear cache + models");
    assert_eq!(
        clear_models.description,
        "Same as above, but here model data is re-imported as well."
    );
    assert_eq!(
        clear_models.confirmation,
        Some("Empty cache, needs restart")
    );
    assert!(clear_models.needs_restart);
    let reextract = about_action_info(AboutAction::ReextractData);
    assert_eq!(reextract.label, "Re-extract data");
    assert_eq!(
        reextract.description,
        "Re-extract game data. Useful after game updates. All objects are freshly extracted from the game RDAs."
    );
    assert_eq!(reextract.confirmation, Some("Are you sure?"));
    assert!(reextract.needs_restart);
    assert_eq!(
        about_action_info(AboutAction::ChooseEditor).execution,
        AboutExecution::Gui
    );
    assert_eq!(about_action_info(AboutAction::Website).label, "Website");
    assert_eq!(about_action_info(AboutAction::Help).label, "Help");
    assert_eq!(about_action_info(AboutAction::Close).label, "Close");
    assert_eq!(
        AboutAction::ClearCache.maintenance(),
        Some(MaintenanceAction::ClearCache)
    );
    assert_eq!(
        AboutAction::ClearCacheAndModels.maintenance(),
        Some(MaintenanceAction::ClearCacheAndModels)
    );
    assert_eq!(
        AboutAction::ReextractData.maintenance(),
        Some(MaintenanceAction::ReextractData)
    );
    assert_eq!(AboutAction::ReleaseUnusedGuids.maintenance(), None);
    assert_eq!(AboutAction::Website.maintenance(), None);
    assert_eq!(
        MaintenanceAction::ClearCache.confirmation(),
        "Empty cache, needs restart"
    );
    assert_eq!(
        MaintenanceAction::ClearCacheAndModels.confirmation(),
        "Empty cache, needs restart"
    );
    assert_eq!(
        MaintenanceAction::ReextractData.confirmation(),
        "Are you sure?"
    );
    assert!(MaintenanceAction::ReextractData.needs_restart());
    assert_eq!(ABOUT_TITLE, "Configuration");
    assert_eq!(ABOUT_CLEANUP_TITLE, "Cleaning up");
    assert_eq!(ABOUT_USER_LABEL, "User Name");
    assert_eq!(ABOUT_BASE_GUID_LABEL, "Base GUID");
    assert_eq!(ABOUT_VALID_GUID_RANGE_LABEL, "Valid GUID range");
    assert_eq!(ABOUT_CHOOSE_EDITOR_LABEL, "Choose your text editor");
    assert_eq!(ABOUT_WEBSITE_LABEL, "Website");
    assert_eq!(ABOUT_CLOSE_LABEL, "Close");
    assert_eq!(ABOUT_WEBSITE_URL, WEBSITE_URL);
    assert_eq!((ABOUT_WINDOW_WIDTH, ABOUT_WINDOW_HEIGHT), (720, 750));
    assert_eq!(inbox_position((100, 50)), (1700, -30));
    assert_eq!(
        help_target(
            &temp.path().join("app"),
            Language::German,
            ABOUT_HELP_ANCHOR
        )
        .tag,
        "settings"
    );
}

#[test]
fn about_user_combo_spinner_and_close_commit_semantics() {
    let mut settings = Settings {
        users: vec![
            UserBaseGuid::new("Bob", 1_400_001_000),
            UserBaseGuid::new("Alice", 1_400_002_000),
        ],
        user_name: "Bob".to_owned(),
        base_guid: 1_400_001_000,
        ..Settings::default()
    };

    // Selecting an existing user switches the name and base GUID.
    let selection = settings.select_user("ALICE");
    assert_eq!(
        selection,
        UserSelection {
            selected: true,
            added: false,
            user_name: "Alice".to_owned(),
            base_guid: 1_400_002_000,
        }
    );
    assert_eq!(settings.user_name, "Alice");
    assert_eq!(settings.base_guid, 1_400_002_000);
    // Selecting an unknown user adds it with the current base GUID.
    let selection = settings.select_user("Carol");
    assert_eq!(
        selection,
        UserSelection {
            selected: true,
            added: true,
            user_name: "Carol".to_owned(),
            base_guid: 1_400_002_000,
        }
    );
    assert!(
        settings
            .users
            .contains(&UserBaseGuid::new("Carol", 1_400_002_000))
    );
    assert_eq!(settings.base_guid, 1_400_002_000);
    // Empty combo text changes nothing.
    let selection = settings.select_user("  ");
    assert!(!selection.selected);
    assert!(!selection.added);
    assert_eq!(settings.user_name, "Carol");
    assert_eq!(settings.users.len(), 3);

    // Spinner: +1000/-1000 steps, clamped to the valid range.
    let mut settings = Settings::default();
    assert_eq!(settings.adjust_base_guid(1), 1_400_001_000);
    assert_eq!(settings.users[0].base_guid, 1_400_001_000);
    settings.set_base_guid(2_099_999_000).unwrap();
    assert_eq!(settings.adjust_base_guid(1), 2_100_000_000);
    assert_eq!(
        settings.adjust_base_guid(5),
        2_100_000_000,
        "the old cap was HIGHEST-1000 and could move down"
    );
    settings.set_base_guid(1_400_000_000).unwrap();
    assert_eq!(settings.adjust_base_guid(-1), 1_400_000_000);
    assert_eq!(settings.adjust_base_guid(-100), 1_400_000_000);
    assert_eq!(settings.users[0].base_guid, 1_400_000_000);
    assert!(matches!(
        settings.set_base_guid(1),
        Err(SettingsError::BaseGuidOutOfRange(1))
    ));
    assert!(matches!(
        settings.set_base_guid(2_100_000_001),
        Err(SettingsError::BaseGuidOutOfRange(2_100_000_001))
    ));

    // About-dialog base GUID input: truncation, valid/invalid handling.
    let mut settings = Settings::default();
    let validation = settings.try_set_base_guid_input("1400000123456");
    assert!(validation.valid);
    assert!(validation.truncated);
    assert_eq!(settings.base_guid, 1_400_000_123);
    assert_eq!(settings.users[0].base_guid, 1_400_000_123);
    let validation = settings.try_set_base_guid_input("14000abc00");
    assert!(!validation.valid);
    assert_eq!(
        settings.base_guid, 1_400_000_123,
        "invalid input not committed"
    );
    assert_eq!(settings.users[0].base_guid, 1_400_000_123);

    // Close button: existing user mapping must be updated, not left stale.
    assert!(matches!(
        settings.update_current_user("Bob", 7),
        Err(SettingsError::BaseGuidOutOfRange(7))
    ));
    settings
        .update_current_user("Bob", 1_400_003_000)
        .expect("commit Bob");
    assert_eq!(settings.user_name, "Bob");
    assert_eq!(settings.base_guid, 1_400_003_000);
    assert!(
        settings
            .users
            .contains(&UserBaseGuid::new("Bob", 1_400_003_000))
    );
    assert_eq!(
        settings
            .users
            .iter()
            .find(|user| user.name == "Bob")
            .unwrap()
            .base_guid,
        1_400_003_000
    );
    // Case-insensitive commit keeps the canonical stored spelling.
    settings
        .update_current_user("bob", 1_400_004_000)
        .expect("commit bob");
    assert_eq!(settings.user_name, "Bob");
    assert_eq!(
        settings
            .users
            .iter()
            .filter(|user| user.name.eq_ignore_ascii_case("bob"))
            .count(),
        1
    );
    assert_eq!(
        settings
            .users
            .iter()
            .find(|user| user.name == "Bob")
            .unwrap()
            .base_guid,
        1_400_004_000
    );
    // Empty user name falls back to the default author.
    settings
        .update_current_user("  ", 1_400_005_000)
        .expect("blank user");
    assert_eq!(settings.user_name, DEFAULT_USER_NAME);
    assert_eq!(settings.base_guid, 1_400_005_000);
}

// ---------------------------------------------------------------------------
// About maintenance actions: clear cache / clear cache+models / re-extract
// ---------------------------------------------------------------------------

#[test]
fn about_maintenance_actions_clear_only_their_documented_paths() {
    let temp = scratch();
    let app = temp.path().join("app");
    // Temp contents.
    write_file(&app.join("Temp/guids.cache"), "g");
    write_file(&app.join("Temp/texts_english.cache"), "t");
    write_file(&app.join("Temp/other.txt"), "o");
    write_file(&app.join("Temp/Population/x.txt"), "p");
    // EditorFiles: folders removed by re-extract and folders that must stay.
    for dir in [
        "_lEffects",
        "_lResidents",
        "FeatureUnlock",
        "PopulationLevel7",
        "RewardItemPool",
        "RewardPool",
        "_tAll",
        "Trigger",
    ] {
        write_file(&app.join("EditorFiles").join(dir).join("f.txt"), "d");
    }
    for dir in ["KeepMe", "Fertility", "_lGlobalBuildMenu", "Population"] {
        write_file(&app.join("EditorFiles").join(dir).join("keep.txt"), "k");
    }
    write_file(&app.join("modgraphics/data/x.dds"), "gfx");
    write_file(&app.join("source_xml/assets.xml"), "<ModOps/>");
    write_file(&app.join("unrelated.txt"), "keep");

    let keep = |app: &Path| {
        assert!(app.join("Temp").is_dir(), "Temp must be recreated");
        assert!(!app.join("Temp/other.txt").exists());
        assert!(app.join("EditorFiles/KeepMe/keep.txt").is_file());
        assert!(app.join("EditorFiles/Fertility/keep.txt").is_file());
        assert!(app.join("EditorFiles/_lGlobalBuildMenu/keep.txt").is_file());
        assert!(app.join("EditorFiles/Population/keep.txt").is_file());
        assert!(app.join("unrelated.txt").is_file());
    };

    // Clear cache: Temp\*.cache + Temp, recreated; nothing else.
    let outcome = execute_maintenance(&app, MaintenanceAction::ClearCache).expect("clear cache");
    assert_eq!(outcome.action, MaintenanceAction::ClearCache);
    assert_eq!(outcome.removed_paths, vec![app.join("Temp")]);
    assert_eq!(
        outcome.removed_cache_files,
        vec![
            app.join("Temp").join("guids.cache"),
            app.join("Temp").join("texts_english.cache"),
        ]
    );
    assert!(outcome.temp_recreated);
    assert!(!outcome.models_flag_written);
    assert!(outcome.needs_restart);
    keep(&app);
    assert!(app.join("modgraphics/data/x.dds").is_file());
    assert!(app.join("source_xml/assets.xml").is_file());
    assert!(!app.join("models").exists());

    // Clear cache + models: same plus the `models` flag for CreateCache -f.
    write_file(&app.join("Temp/a.cache"), "a");
    write_file(&app.join("Temp/b.txt"), "b");
    let outcome =
        execute_maintenance(&app, MaintenanceAction::ClearCacheAndModels).expect("clear + models");
    assert_eq!(outcome.action, MaintenanceAction::ClearCacheAndModels);
    assert_eq!(outcome.removed_paths, vec![app.join("Temp")]);
    assert_eq!(outcome.removed_cache_files, vec![app.join("Temp/a.cache")]);
    assert!(outcome.models_flag_written);
    assert_eq!(
        fs::read(app.join("models")).unwrap(),
        MODELS_FLAG_CONTENT.as_bytes()
    );
    keep(&app);
    assert!(app.join("modgraphics/data/x.dds").is_file());

    // Re-extract data: the extracted target folders + modgraphics +
    // source_xml + Temp; unrelated EditorFiles folders stay.
    fs::remove_file(app.join("models")).unwrap();
    write_file(&app.join("Temp/c.cache"), "c");
    let outcome = execute_maintenance(&app, MaintenanceAction::ReextractData).expect("re-extract");
    assert_eq!(outcome.action, MaintenanceAction::ReextractData);
    let expected_removed: Vec<PathBuf> = [
        "_lEffects",
        "_lResidents",
        "FeatureUnlock",
        "PopulationLevel7",
        "RewardItemPool",
        "RewardPool",
        "_tAll",
        "Trigger",
    ]
    .iter()
    .map(|dir| app.join("EditorFiles").join(dir))
    .chain([
        app.join("modgraphics"),
        app.join("source_xml"),
        app.join("Temp"),
    ])
    .collect();
    assert_eq!(outcome.removed_paths, expected_removed);
    assert_eq!(outcome.removed_cache_files, vec![app.join("Temp/c.cache")]);
    assert!(outcome.temp_recreated);
    assert!(!outcome.models_flag_written);
    assert!(!app.join("models").exists());
    keep(&app);
    assert!(!app.join("modgraphics").exists());
    assert!(!app.join("source_xml").exists());
    assert!(!app.join("EditorFiles/_tAll").exists());
    assert!(!app.join("EditorFiles/Trigger").exists());
    assert!(app.join("EditorFiles/Population").is_dir());
    assert!(app.join("EditorFiles/KeepMe").is_dir());

    // No Temp at all: clear cache still recreates it.
    fs::remove_dir_all(app.join("Temp")).unwrap();
    let outcome = execute_maintenance(&app, MaintenanceAction::ClearCache).expect("empty temp");
    assert!(outcome.removed_cache_files.is_empty());
    assert!(!outcome.removed_paths.contains(&app.join("Temp")));
    assert!(outcome.temp_recreated);
    assert!(app.join("Temp").is_dir());
}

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

const TEMP_MENU_BASE: &str = r#"<ModOps>
  <ModOp GUID="112790" Type="Replace" Path="/">
    <Asset>
      <Template>ConstructionCategory</Template>
      <Values>
        <Standard><GUID>112790</GUID><Name>Base Menu</Name></Standard>
        <ConstructionCategory>
          <BuildingList>
            <Item><Building>1</Building></Item>
            <Item><Building>2</Building></Item>
          </BuildingList>
        </ConstructionCategory>
      </Values>
    </Asset>
  </ModOp>
</ModOps>
"#;

const TEMP_MENU_DEMANDS: &str = r#"<ModOps>
  <ModOp GUID="1010343" Type="Replace" Path="/">
    <Asset>
      <Template>PopulationLevel7</Template>
      <Values>
        <Standard>
          <GUID>1010343</GUID>
          <Name>Pop Original</Name>
          <PopulationInputs><Item><Product>1</Product></Item></PopulationInputs>
        </Standard>
      </Values>
    </Asset>
  </ModOp>
</ModOps>
"#;

fn temp_menu_mod_assets(building: &str) -> String {
    format!(
        r#"<ModOps>
  <ModOp Type="addPrevSibling" GUID="112790" Path="/Values/ConstructionCategory/BuildingList/Item[Building=2 or (position()=2 and (not(../Item[Building='2'])))]">
    <Item><Building>{building}</Building></Item>
  </ModOp>
  <ModOp Type="addnextsibling" GUID="112790">
    <Asset>
      <Template>ProductionChain</Template>
      <Values>
        <Standard><GUID>{building}</GUID><Name>new chain</Name></Standard>
        <ProductionChain><Building>500</Building></ProductionChain>
      </Values>
    </Asset>
  </ModOp>
</ModOps>
"#
    )
}

#[test]
fn create_temp_menu_helper_refreshes_databases_and_previews() {
    let temp = scratch();
    let app = temp.path().join("app");
    let game = game_dir(temp.path());
    write_file(
        &app.join("EditorFiles/_lGlobalBuildMenu/org/000000 BuildMenus.xml"),
        TEMP_MENU_BASE,
    );
    write_file(
        &app.join("EditorFiles/Population/000000 [Demands].xml"),
        TEMP_MENU_DEMANDS,
    );
    write_file(
        &game.join("mods/_MyMod/data/config/export/main/asset/assets.xml"),
        temp_menu_mod_assets("1400000001"),
    );
    let icons = IconTable::from_pairs([
        ("1", "icon1.png"),
        ("2", "icon2.png"),
        ("112790", "menu.png"),
        ("1400000001", "icon_mod.png"),
        ("1400000002", "icon_mod2.png"),
        ("1400000003", "icon_mod3.png"),
    ]);

    // UPDATEBUILDMENUS + UPDATEMENUPREVIEW for the region menu (112790).
    let outcome = create_temp_menu(&app, &game, true, true, Some("112790"), &icons)
        .expect("create temp menu");
    assert_eq!(outcome.update.mods_scanned, 1);
    assert_eq!(outcome.update.menu_patches_applied, 1);
    assert_eq!(outcome.update.menu_ops_applied, 2);
    let menu_file = app.join("EditorFiles/_lGlobalBuildMenu/000000 BuildMenus.xml");
    assert_eq!(outcome.update.menu_file, menu_file);
    let menu_text = fs::read_to_string(&menu_file).unwrap();
    assert!(menu_text.contains("<Building>1400000001</Building>"));
    assert!(menu_text.contains("<GUID>1400000001</GUID>"));
    // The working population database was seeded from EditorFiles/Population.
    assert!(outcome.update.demands_file.is_file());
    assert_eq!(outcome.menu_id.as_deref(), Some("112790"));
    assert_eq!(
        outcome.loaded_menu,
        vec!["1".to_owned(), "1400000001".to_owned(), "2".to_owned()]
    );
    let preview = outcome.preview.as_ref().expect("preview composed");
    assert_eq!(preview.menu_id, "112790");
    assert_eq!(preview.slots.len(), 15);
    assert_eq!(preview.slots[0].guid, "1");
    assert_eq!(preview.slots[1].guid, "1400000001");
    assert_eq!(preview.slots[2].guid, "2");
    assert_eq!(preview.loaded_len, 3);
    assert!(preview.slots[3..].iter().all(|slot| slot.guid.is_empty()));

    // No menu id: the databases are still refreshed, no preview is loaded.
    let refreshed =
        create_temp_menu(&app, &game, true, true, None, &IconTable::new()).expect("refresh only");
    assert!(refreshed.preview.is_none());
    assert!(refreshed.menu_id.is_none());
    assert!(refreshed.loaded_menu.is_empty());
    assert_eq!(refreshed.update.menu_patches_applied, 1);

    // `use_global_menu = false` scans `<app>/new_mods` instead of the game.
    write_file(
        &app.join("new_mods/_TargetMod/data/config/export/main/asset/assets.xml"),
        temp_menu_mod_assets("1400000003"),
    );
    let target =
        create_temp_menu(&app, &game, true, false, Some("112790"), &icons).expect("target scan");
    assert_eq!(target.update.mods_scanned, 1);
    assert_eq!(
        target.loaded_menu,
        vec!["1".to_owned(), "1400000003".to_owned(), "2".to_owned()]
    );

    // No modtool_first: the target folder is `new_mods/TargetMod` (no `_`).
    write_file(
        &app.join("new_mods/PlainMod/data/config/export/main/asset/assets.xml"),
        temp_menu_mod_assets("1400000002"),
    );
    let plain =
        create_temp_menu(&app, &game, false, false, None, &icons).expect("plain target scan");
    assert_eq!(plain.update.mods_scanned, 2);

    // Missing original snapshot → structured build-menu error.
    let temp_empty = scratch();
    let empty_app = temp_empty.path().join("app");
    let empty_game = game_dir(temp_empty.path());
    let error =
        create_temp_menu(&empty_app, &empty_game, true, true, None, &IconTable::new()).unwrap_err();
    assert!(matches!(error, SettingsError::BuildMenu(_)), "{error}");

    // The shipped distribution tree is refused.
    let shipped = fake_shipped_tree(temp_empty.path());
    let error =
        create_temp_menu(&shipped, &empty_game, true, true, None, &IconTable::new()).unwrap_err();
    assert!(matches!(error, SettingsError::ShippedTree(_)), "{error}");
    assert_eq!(
        fs::read(shipped.join("ModTool/res/marker.txt")).unwrap(),
        b"keep"
    );
}
