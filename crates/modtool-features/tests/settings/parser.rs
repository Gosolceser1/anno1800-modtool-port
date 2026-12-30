use super::*;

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
