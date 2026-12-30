//! Integration tests for the AutoIt translation/localization backend port.
//!
//! All fixtures are synthetic unless a test explicitly says "real"; real-data
//! tests read only files shipped with the workspace and return early (skip)
//! when those files are not present. Everything written goes into a temporary
//! directory below `target/tmp/translation-port/` and is cleaned up by
//! `tempfile`. Test names, comments and assertions are English; German and
//! other localized strings are test data taken from the recovered source or
//! the real files.

use std::fs;
use std::path::{Path, PathBuf};

use modtool_core::asset_xml::Document;
use modtool_features::translation::*;
use tempfile::TempDir;

// ---------------------------------------------------------------------------
// Fixtures and helpers
// ---------------------------------------------------------------------------

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..")
}

fn scratch_dir() -> TempDir {
    let base = workspace_root()
        .join("target")
        .join("tmp")
        .join("translation-port");
    fs::create_dir_all(&base).expect("create scratch directory under target/tmp/translation-port");
    tempfile::Builder::new()
        .prefix("test-")
        .tempdir_in(&base)
        .expect("create test temp dir")
}

fn write_file(path: &Path, content: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create fixture parent directory");
    }
    fs::write(path, content).expect("write fixture file");
}

fn read_file(path: &Path) -> String {
    fs::read_to_string(path).expect("read file as UTF-8")
}

/// Extract `(GUID, Text)` pairs from any `<Text>` element that has both a
/// direct `<GUID>` child and a direct `<Text>` child (mod language XML).
fn mod_text_entries(path: &Path) -> Vec<(String, String)> {
    let document =
        Document::parse_bytes(&fs::read(path).expect("read XML bytes")).expect("parse XML fixture");
    let mut entries = Vec::new();
    for node in document.descendants_named(document.root(), "Text") {
        let (Some(guid), Some(text)) = (document.child(node, "GUID"), document.child(node, "Text"))
        else {
            continue;
        };
        entries.push((
            document.text_content(guid).unwrap_or_default().into_owned(),
            document.text_content(text).unwrap_or_default().into_owned(),
        ));
    }
    entries
}

fn expected_entries(expected: &[(&str, &str)]) -> Vec<(String, String)> {
    expected
        .iter()
        .map(|(guid, text)| ((*guid).to_owned(), (*text).to_owned()))
        .collect()
}

fn assert_mod_entries(path: &Path, expected: &[(&str, &str)]) {
    assert_eq!(
        mod_text_entries(path),
        expected_entries(expected),
        "entries of {}",
        path.display()
    );
}

fn game_language(name: &str) -> GameLanguage {
    GameLanguage::new(name).expect("valid test game language")
}

const GUI_FIXTURE: &str = r#"<?xml version="1.0"?>
<Translations>
	<!-- translator fixture comment -->
	<Extra id="keep"><foo>bar</foo></Extra>
	<Item>
		<gui>Close</gui>
		<trans>Schließen</trans>
	</Item>
	<Item>
		<gui>Multi\nLine</gui>
		<trans>Zeile1\nZeile2</trans>
	</Item>
	<Item>
		<gui>It's &amp; fine</gui>
		<trans>Es &amp; gut</trans>
	</Item>
	<Item>
		<gui> in menu </gui>
		<trans> im Menü </trans>
	</Item>
	<Item>
		<gui>GUID is in use by</gui>
		<trans/>
	</Item>
	<Item>
		<gui>GUID is in use by</gui>
		<trans>GUID in Benutzung von</trans>
	</Item>
	<Item>
		<gui>Empty first</gui>
		<trans/>
	</Item>
	<Item>
		<gui>Empty first</gui>
		<trans>Real value</trans>
	</Item>
	<Item>
		<gui>Nonempty first</gui>
		<trans>Keep me</trans>
	</Item>
	<Item>
		<gui>Nonempty first</gui>
		<trans/>
	</Item>
	<Item>
		<gui>No trans</gui>
	</Item>
	<Item>
		<gui>Blank only</gui>
		<trans> </trans>
	</Item>
	<Item>
		<gui>Keep me</gui>
		<trans>Schlüssel</trans>
	</Item>
	<Item>
		<gui>Dup nonempty</gui>
		<trans>Erster</trans>
	</Item>
	<Item>
		<gui>Dup nonempty</gui>
		<trans>Zweiter</trans>
	</Item>
</Translations>
"#;

// ---------------------------------------------------------------------------
// Language tables and selection
// ---------------------------------------------------------------------------

#[test]
fn language_table_and_defaults_match_autoit() {
    assert_eq!(Language::default(), Language::English);
    assert_eq!(Language::English.index(), 0);
    assert_eq!(GameLanguage::default(), game_language("english"));
    assert_eq!(GameLanguage::default().as_str(), "english");

    let names = [
        "English",
        "German",
        "French",
        "Italian",
        "Chinese",
        "Japanese",
        "Korean",
        "Polish",
        "Russian",
        "Spanish",
        "Taiwanese",
    ];
    let suffixes = [
        "eng", "ger", "fra", "ita", "chn", "jap", "kor", "pol", "rus", "spa", "twn",
    ];
    let game_names = [
        "english",
        "german",
        "french",
        "italian",
        "chinese",
        "japanese",
        "korean",
        "polish",
        "russian",
        "spanish",
        "taiwanese",
    ];
    let text_files = [
        "texts_english.xml",
        "texts_german.xml",
        "texts_french.xml",
        "texts_italian.xml",
        "texts_chinese.xml",
        "texts_japanese.xml",
        "texts_korean.xml",
        "texts_polish.xml",
        "texts_russian.xml",
        "texts_spanish.xml",
        "texts_taiwanese.xml",
    ];
    assert_eq!(Language::ALL.len(), 11);

    for (index, language) in Language::ALL.into_iter().enumerate() {
        assert_eq!(language.index(), index);
        assert_eq!(Language::from_index(index), Some(language));
        assert_eq!(language.gui_name(), names[index]);
        assert_eq!(language.suffix(), suffixes[index]);
        assert_eq!(language.game_language_name(), game_names[index]);
        assert_eq!(language.text_file_name(), text_files[index]);
        assert_eq!(Language::from_gui_name(names[index]), Some(language));
        assert_eq!(
            Language::from_gui_name(&names[index].to_lowercase()),
            Some(language)
        );
        assert_eq!(Language::from_suffix(suffixes[index]), Some(language));
        assert_eq!(
            Language::from_game_language(game_names[index]),
            Some(language)
        );
        assert_eq!(language.game_language(), game_language(game_names[index]));
        assert_eq!(
            game_language_for_choice(index).unwrap(),
            game_language(game_names[index])
        );
        let parsed: Language = names[index].parse().expect("parse GUI name");
        assert_eq!(parsed, language);
        let parsed_index: Language = index.to_string().parse().expect("parse index");
        assert_eq!(parsed_index, language);
        let parsed_game: Language = game_names[index].parse().expect("parse game name");
        assert_eq!(parsed_game, language);
    }

    assert_eq!(Language::from_index(11), None);
    assert_eq!(Language::from_gui_name("Klingon"), None);
    assert_eq!(Language::from_suffix("xyz"), None);
    assert_eq!(Language::from_game_language("brazilian"), None);
    assert!(matches!(
        "Klingon".parse::<Language>(),
        Err(TranslationError::InvalidLanguage(_))
    ));
    assert_eq!(
        game_language_for_choice(11).unwrap_err().to_string(),
        "invalid language selection \"11\""
    );

    // Game language identifiers are validated and normalized so they cannot
    // escape the mod/cache directory through a filename.
    assert_eq!(GameLanguage::new(" German ").unwrap().as_str(), "german");
    assert_eq!(
        game_language("brazilian").text_file_name(),
        "texts_brazilian.xml"
    );
    assert_eq!(
        game_language("german").cache_file_name(),
        "texts_german.cache"
    );
    assert_eq!(
        game_language("german").text_relative_path(),
        PathBuf::from("data")
            .join("config")
            .join("gui")
            .join("texts_german.xml")
    );
    for invalid in [
        "",
        "   ",
        "../german",
        "ger/man",
        "ger.man",
        "ger man",
        "ger\\man",
        "ger:man",
    ] {
        assert!(
            matches!(
                GameLanguage::new(invalid),
                Err(TranslationError::InvalidGameLanguage(_))
            ),
            "should reject game language {invalid:?}"
        );
    }
    assert_eq!("german".parse::<GameLanguage>().unwrap().as_str(), "german");

    assert_eq!(
        local_translation_path(Path::new("APP"), Language::German),
        Path::new("APP").join("local").join("trans_ger.xml")
    );
    assert_eq!(
        html_home_path(Path::new("APP"), Language::English),
        Path::new("APP")
            .join("html")
            .join("eng")
            .join("modtool.htm")
    );
    assert_eq!(
        mod_gui_dir(Path::new("ROOT")),
        Path::new("ROOT").join("data").join("config").join("gui")
    );
    // SORTER: underscore-prefixed mod folders are the AutoIt default.
    assert_eq!(sort_prefix(true), "_");
    assert_eq!(sort_prefix(false), "");
    assert_eq!(BASE_GUID_LOWEST, 1_400_000_000);
    assert_eq!(LEGACY_TRANSLATION_SEED, "trans_ger.xml");
    assert_eq!(MOD_GUI_DIR, "data/config/gui");
}

#[test]
fn language_selection_switches_and_falls_back() {
    let temp = scratch_dir();
    let app_dir = temp.path().join("app");
    let local_dir = app_dir.join("local");
    write_file(
        &local_dir.join("trans_ger.xml"),
        r#"<?xml version="1.0"?>
<Translations>
	<Item><gui>Close</gui><trans>Schließen</trans></Item>
	<Item><gui>Home</gui><trans>Startseite</trans></Item>
	<Item><gui>&lt;&lt;No translate&gt;&gt;</gui><trans>Bleibt</trans></Item>
</Translations>
"#,
    );

    let mut selection = LanguageSelection::default();
    assert_eq!(selection.ui_language(), Language::English);
    assert_eq!(selection.game_language().as_str(), "english");
    assert!(selection.gui_translations().is_none());
    // Before CREATEGUITRANS ($ODICTTRANS = 0) autoit GUI_TRANSLATE returns
    // the text untouched, markers included.
    assert_eq!(selection.translate("Close"), "Close");
    assert_eq!(selection.gt("<<Close>>"), "<<Close>>");
    assert_eq!(gui_translate(None, "<<Close>>"), "<<Close>>");

    // SETLANG/CREATEGUITRANS for English creates the missing local file.
    selection
        .load_gui_translations(&local_dir)
        .expect("load current UI translations");
    assert!(local_dir.join("trans_eng.xml").is_file());
    assert!(selection.gui_translations().is_some());
    assert_eq!(selection.translate("Close"), "Close");
    assert_eq!(selection.translate("<<Close>>"), "Close");

    // GUISWITCHLANG + SETLANG + GAMESWITCHLANG backend for German.
    selection
        .switch_language(&local_dir, 1)
        .expect("switch to German");
    assert_eq!(selection.ui_language(), Language::German);
    assert_eq!(selection.game_language().as_str(), "german");
    let translations = selection.gui_translations().expect("German dictionary");
    assert_eq!(translations.len(), 3);
    assert_eq!(selection.translate("Close"), "Schließen");
    assert_eq!(selection.gt("Home"), "Startseite");
    assert_eq!(selection.gt("<<No translate>>"), "Bleibt");
    assert_eq!(selection.translate("Unknown"), "Unknown");
    assert_eq!(
        html_home_path(&app_dir, selection.ui_language()),
        app_dir.join("html").join("ger").join("modtool.htm")
    );

    // GAMESWITCHLANG alone changes the game language, not the UI dictionary.
    assert_eq!(
        selection.game_switch_lang(2).unwrap(),
        game_language("french")
    );
    assert_eq!(selection.ui_language(), Language::German);
    assert_eq!(selection.game_language().as_str(), "french");

    // SETLANG alone changes the UI language; game language is untouched.
    selection
        .set_ui_language(&local_dir, 4)
        .expect("switch UI to Chinese");
    assert_eq!(selection.ui_language(), Language::Chinese);
    assert_eq!(selection.game_language().as_str(), "french");
    assert!(local_dir.join("trans_chn.xml").is_file());
    assert_eq!(selection.translate("Close"), "Close");

    // Invalid selections are rejected without changing state.
    let before_ui = selection.ui_language();
    let before_game = selection.game_language().clone();
    let before_rows = selection
        .gui_translations()
        .expect("dictionary")
        .translation_rows();
    assert!(matches!(
        selection.set_ui_language(&local_dir, 11),
        Err(TranslationError::InvalidLanguageSelection(_))
    ));
    assert!(matches!(
        selection.switch_language(&local_dir, 11),
        Err(TranslationError::InvalidLanguageSelection(_))
    ));
    assert!(matches!(
        selection.game_switch_lang(11),
        Err(TranslationError::InvalidLanguageSelection(_))
    ));
    assert_eq!(selection.ui_language(), before_ui);
    assert_eq!(selection.game_language(), &before_game);
    assert_eq!(
        selection
            .gui_translations()
            .expect("dictionary")
            .translation_rows(),
        before_rows
    );

    selection
        .set_language(&local_dir, Language::German)
        .expect("set German");
    assert_eq!(selection.translate("Close"), "Schließen");
    selection.set_game_language(game_language("brazilian"));
    assert_eq!(selection.game_language().as_str(), "brazilian");
    assert_eq!(selection.translate("Home"), "Startseite");

    // INILOAD fallback fix: missing requested game text file -> English, never German.
    let game_texts = temp.path().join("game_texts");
    fs::create_dir_all(&game_texts).unwrap();
    write_file(&game_texts.join("texts_english.xml"), "<TextExport/>");
    write_file(&game_texts.join("texts_german.xml"), "<TextExport/>");
    write_file(&game_texts.join("texts_brazilian.xml"), "<TextExport/>");
    assert_eq!(
        resolve_game_language_fallback(&game_language("german"), &game_texts),
        game_language("german")
    );
    assert_eq!(
        resolve_game_language_fallback(&game_language("brazilian"), &game_texts),
        game_language("brazilian")
    );
    assert_eq!(
        resolve_game_language_fallback(&game_language("french"), &game_texts),
        game_language("english")
    );
    assert_eq!(
        resolve_game_language_fallback(&game_language("klingon"), &game_texts),
        game_language("english")
    );
    let empty_dir = temp.path().join("empty_game_texts");
    fs::create_dir_all(&empty_dir).unwrap();
    assert_eq!(
        resolve_game_language_fallback(&game_language("german"), &empty_dir),
        game_language("english")
    );
}

// ---------------------------------------------------------------------------
// GUI translation dictionary and translator backend
// ---------------------------------------------------------------------------

#[test]
fn gui_translation_lookup_markers_newlines_and_duplicate_resolution() {
    let temp = scratch_dir();
    let path = temp.path().join("local").join("trans_ger.xml");
    write_file(&path, GUI_FIXTURE);
    let dictionary = GuiTranslations::load(&path).expect("load GUI fixture");
    assert_eq!(dictionary.path(), path.as_path());
    assert_eq!(dictionary.len(), 10);
    assert!(!dictionary.is_empty());

    // Duplicate GUI keys: the real trans_ger.xml has an empty first <trans/>
    // for "GUID is in use by"; empty translations are ignored and the last
    // non-empty one wins.
    assert_eq!(dictionary.translate("Close"), "Schließen");
    assert_eq!(
        dictionary.translate("GUID is in use by"),
        "GUID in Benutzung von"
    );
    assert_eq!(dictionary.translate("Empty first"), "Real value");
    // A later empty translation does not erase an earlier real one.
    assert_eq!(dictionary.translate("Nonempty first"), "Keep me");
    // The real file has many duplicate GUI keys with different non-empty
    // translations (e.g. "All" -> "Alle"/"ALLE"); the first one still wins.
    assert_eq!(dictionary.translate("Dup nonempty"), "Erster");
    // Whitespace around GUI keys/values is significant.
    assert_eq!(dictionary.translate(" in menu "), " im Menü ");
    assert_eq!(dictionary.translate("Blank only"), " ");
    // Entities are decoded once by the DOM.
    assert_eq!(dictionary.translate("It's & fine"), "Es & gut");
    // Literal \n in a translation becomes CRLF; the key's \n matches too.
    assert_eq!(dictionary.translate("Multi\\nLine"), "Zeile1\r\nZeile2");
    assert_eq!(dictionary.translate("Keep me"), "Schlüssel");
    assert!(dictionary.contains_key("Close"));
    assert!(!dictionary.contains_key("No trans"));
    assert!(!dictionary.contains_key("Unknown"));
    assert_eq!(dictionary.get("Close"), Some("Schließen"));

    // Missing keys fall back to the source string, with <<...>> markers stripped.
    assert_eq!(dictionary.translate("No trans"), "No trans");
    assert_eq!(dictionary.translate("Unknown"), "Unknown");
    // Fallback newline encoding is expanded too, so an untranslated tooltip
    // with the AutoIt "\n" convention does not show a raw backslash-n.
    assert_eq!(dictionary.translate("Unknown\\nKey"), "Unknown\r\nKey");
    assert_eq!(
        dictionary
            .translate("Manual settings are NOT recommended!\\nUse [Choose boosters] instead."),
        "Manual settings are NOT recommended!\r\nUse [Choose boosters] instead."
    );
    assert_eq!(dictionary.translate("<<Unknown>>"), "Unknown");
    assert_eq!(dictionary.translate("<<Close>>"), "Close");
    assert_eq!(dictionary.translate("<<No closing"), "No closing");
    assert_eq!(dictionary.translate("<<"), "");
    assert_eq!(dictionary.translate("<<a"), "a");
    assert_eq!(dictionary.translate("<<a>>>"), "a>");
    assert_eq!(dictionary.gt("<<Home>>"), "Home");
    assert_eq!(gui_translate(Some(&dictionary), "Close"), "Schließen");
    assert_eq!(gui_translate(None, "Close"), "Close");
    assert_eq!(gui_translate(None, "<<Close>>"), "<<Close>>");

    // REFRESHTRANSLIST rows are paired per Item and include empty translations.
    let rows = dictionary.translation_rows();
    assert_eq!(rows.len(), 15);
    let count = |gui: &str, trans: &str| {
        rows.iter()
            .filter(|row| row.0 == gui && row.1 == trans)
            .count()
    };
    assert_eq!(count("Close", "Schließen"), 1);
    assert_eq!(count("GUID is in use by", ""), 1);
    assert_eq!(count("GUID is in use by", "GUID in Benutzung von"), 1);
    assert_eq!(count("Empty first", ""), 1);
    assert_eq!(count("Empty first", "Real value"), 1);
    assert_eq!(count("Nonempty first", "Keep me"), 1);
    assert_eq!(count("Nonempty first", ""), 1);
    assert_eq!(count("No trans", ""), 1);
    assert_eq!(count("Blank only", " "), 1);
    assert_eq!(count("It's & fine", "Es & gut"), 1);
    assert_eq!(count("Dup nonempty", "Erster"), 1);
    assert_eq!(count("Dup nonempty", "Zweiter"), 1);

    // Loading creates a missing file (CREATEGUITRANS).
    let missing = temp.path().join("missing").join("trans_fra.xml");
    let created = GuiTranslations::load_or_create(&missing).expect("create GUI translations");
    assert!(created.is_empty());
    // An existing-but-empty dictionary still performs marker stripping and
    // newline expansion (AutoIt's CREATEGUITRANS returned 0 for an empty file,
    // which disabled both).
    assert_eq!(created.translate("<<Open>>"), "Open");
    assert_eq!(created.translate("Line\\nBreak"), "Line\r\nBreak");
    assert!(missing.is_file());
    let raw = read_file(&missing);
    assert!(raw.starts_with("<?xml version=\"1.0\"?>"));
    assert!(raw.contains("<Translations>"));
    assert_eq!(GuiTranslations::load(&missing).unwrap().len(), 0);

    // An existing malformed file is not overwritten by load_or_create.
    let broken = temp.path().join("broken_trans.xml");
    write_file(&broken, "<!DOCTYPE Translations><Translations/>");
    assert!(GuiTranslations::load_or_create(&broken).is_err());
    assert_eq!(read_file(&broken), "<!DOCTYPE Translations><Translations/>");

    assert!(matches!(
        GuiTranslations::load(&temp.path().join("does-not-exist.xml")),
        Err(TranslationError::MissingFile(_))
    ));
    let wrong_root = temp.path().join("wrong_root.xml");
    write_file(&wrong_root, "<NotTranslations/>");
    assert!(matches!(
        GuiTranslations::load(&wrong_root),
        Err(TranslationError::UnexpectedRoot { .. })
    ));
}

#[test]
fn gui_translation_rows_are_paired_per_item() {
    let temp = scratch_dir();
    let path = temp.path().join("trans_xx.xml");
    write_file(
        &path,
        r#"<?xml version="1.0"?>
<Translations>
	<Item><gui>A</gui></Item>
	<Item><gui>B</gui><trans>XB</trans></Item>
	<Item><trans>OnlyTrans</trans></Item>
	<Item><gui>C</gui><trans></trans></Item>
	<Item><gui>D</gui><trans>First</trans><trans>Second</trans></Item>
	<Item><gui>E</gui><trans>First nonempty</trans><trans>Later nonempty</trans></Item>
	<Item><trans/></Item>
</Translations>
"#,
    );
    let dictionary = GuiTranslations::load(&path).expect("load fixture");
    assert_eq!(
        dictionary.translation_rows(),
        vec![
            ("A".to_owned(), String::new()),
            ("B".to_owned(), "XB".to_owned()),
            (String::new(), "OnlyTrans".to_owned()),
            ("C".to_owned(), String::new()),
            ("D".to_owned(), "First".to_owned()),
            ("E".to_owned(), "First nonempty".to_owned()),
        ]
    );
    // Effective entries: only Items with a non-empty trans; no mispairing.
    assert_eq!(dictionary.len(), 3);
    assert_eq!(dictionary.translate("A"), "A");
    assert_eq!(dictionary.translate("B"), "XB");
    assert_eq!(dictionary.translate("C"), "C");
    assert_eq!(dictionary.translate("D"), "First");
    assert_eq!(dictionary.translate("E"), "First nonempty");
    assert!(!dictionary.contains_key(""));
}

#[test]
fn gui_translator_edits_persist_and_update_duplicates() {
    let temp = scratch_dir();
    let path = temp.path().join("trans_ger.xml");
    write_file(&path, GUI_FIXTURE);
    let mut dictionary = GuiTranslations::load(&path).expect("load fixture");

    // Double-click path: update every Item with this GUI key (both duplicates),
    // not just the first one.
    let updated = dictionary
        .update_translation_by_gui("GUID is in use by", "Neu")
        .expect("update duplicates");
    assert_eq!(updated, 2);
    assert_eq!(dictionary.translate("GUID is in use by"), "Neu");
    let reloaded = GuiTranslations::load(&path).expect("reload after edit");
    assert_eq!(reloaded.translate("GUID is in use by"), "Neu");
    assert_eq!(
        reloaded
            .translation_rows()
            .iter()
            .filter(|row| row.0 == "GUID is in use by")
            .count(),
        2
    );
    assert!(
        reloaded
            .translation_rows()
            .iter()
            .all(|row| row.0 != "GUID is in use by" || row.1 == "Neu")
    );

    // Quotes/ampersands/angle brackets in GUI keys and translations must not
    // break lookups or produce malformed XML.
    assert_eq!(
        dictionary
            .update_translation_by_gui("It's & fine", "Neu & <besser>")
            .unwrap(),
        1
    );
    assert_eq!(dictionary.translate("It's & fine"), "Neu & <besser>");
    let raw = read_file(&path);
    assert!(raw.contains("Neu &amp; &lt;besser&gt;"));
    assert!(raw.contains("It's &amp; fine"));

    // No match -> no write.
    let bytes_before = fs::read(&path).unwrap();
    assert_eq!(
        dictionary
            .update_translation_by_gui("Missing key", "nope")
            .unwrap(),
        0
    );
    assert_eq!(fs::read(&path).unwrap(), bytes_before);

    // A GUI key with no <trans> gets one created instead of being skipped.
    assert_eq!(
        dictionary
            .update_translation_by_gui("No trans", "Jetzt da")
            .unwrap(),
        1
    );
    assert_eq!(dictionary.translate("No trans"), "Jetzt da");

    // Updating by old translation changes every translation with that value,
    // but must not touch an Item whose GUI *key* happens to equal the value.
    assert_eq!(
        dictionary
            .update_translation_by_old_trans("Keep me", "Behalten")
            .unwrap(),
        1
    );
    assert_eq!(dictionary.translate("Nonempty first"), "Behalten");
    assert_eq!(dictionary.translate("Keep me"), "Schlüssel");
    assert_eq!(
        dictionary
            .update_translation_by_old_trans("does not exist", "x")
            .unwrap(),
        0
    );

    // GUITRANSLATOR control-click branches, in the original order.
    assert_eq!(
        dictionary.apply_control_edit("", "x").unwrap(),
        ControlEditOutcome::EmptyInput
    );
    assert_eq!(
        dictionary.apply_control_edit("x", "").unwrap(),
        ControlEditOutcome::EmptyInput
    );
    // Displayed translation -> edit the translation(s) that produced it.
    assert_eq!(
        dictionary
            .apply_control_edit("Schließen", "Zumachen")
            .unwrap(),
        ControlEditOutcome::UpdatedByTranslation(1)
    );
    assert_eq!(dictionary.translate("Close"), "Zumachen");
    // Both duplicate Items show "Neu", so both are updated.
    assert_eq!(
        dictionary.apply_control_edit("Neu", "Neuer").unwrap(),
        ControlEditOutcome::UpdatedByTranslation(2)
    );
    assert_eq!(dictionary.translate("GUID is in use by"), "Neuer");
    // Untranslated control text matching a GUI key.
    assert_eq!(
        dictionary.apply_control_edit("Close", "Schließen").unwrap(),
        ControlEditOutcome::UpdatedByGui(1)
    );
    assert_eq!(dictionary.translate("Close"), "Schließen");
    // Clicked control not present in the dictionary: add it directly (no
    // dependency on local/trans_ger.xml or a German seed file).
    assert_eq!(
        dictionary
            .apply_control_edit("Untranslated control", "Übersetzt")
            .unwrap(),
        ControlEditOutcome::Added
    );
    assert_eq!(dictionary.translate("Untranslated control"), "Übersetzt");
    assert!(
        dictionary
            .translation_rows()
            .contains(&("Untranslated control".to_owned(), "Übersetzt".to_owned()))
    );

    // Upsert appends once and updates thereafter.
    assert_eq!(
        dictionary
            .upsert_translation_by_gui("Brand New", "Ganz neu")
            .unwrap(),
        UpsertOutcome::Added
    );
    assert_eq!(
        dictionary
            .upsert_translation_by_gui("Brand New", "Ganz neu 2")
            .unwrap(),
        UpsertOutcome::Updated(1)
    );
    assert_eq!(dictionary.translate("Brand New"), "Ganz neu 2");
    assert_eq!(
        dictionary
            .translation_rows()
            .iter()
            .filter(|row| row.0 == "Brand New")
            .count(),
        1
    );

    // Existing comments and unknown elements survive edits; the file parses.
    let final_raw = read_file(&path);
    assert!(final_raw.contains("<!-- translator fixture comment -->"));
    assert!(final_raw.contains("<Extra id=\"keep\"><foo>bar</foo></Extra>"));
    let final_doc = Document::parse_bytes(&fs::read(&path).unwrap()).expect("final XML parses");
    assert!(final_doc.is_well_formed());
    let final_loaded = GuiTranslations::load(&path).expect("final reload");
    assert_eq!(final_loaded.translate("Close"), "Schließen");
    assert_eq!(final_loaded.translate("Brand New"), "Ganz neu 2");

    // External changes are picked up by reload().
    let raw = read_file(&path).replace("Schließen", "Extern");
    write_file(&path, &raw);
    dictionary.reload().expect("reload external edit");
    assert_eq!(dictionary.translate("Close"), "Extern");
}

#[test]
fn create_language_xml_seeds_missing_keys_and_preserves_existing() {
    let temp = scratch_dir();
    let res_dir = temp.path().join("res");
    let seed = res_dir.join("trans_ger.xml");
    write_file(
        &seed,
        r#"<?xml version="1.0"?>
<Translations>
	<Item><gui>Close</gui><trans>Schließen</trans></Item>
	<Item><gui>It's &amp; fine</gui><trans>Es &amp; gut</trans></Item>
	<Item><gui> in menu </gui><trans> im Menü </trans></Item>
	<Item><gui>Close</gui><trans>Doppelt</trans></Item>
	<Item><gui></gui><trans>leer</trans></Item>
	<Item><trans>no gui</trans></Item>
</Translations>
"#,
    );
    let target = temp.path().join("local").join("trans_eng.xml");

    // Missing target: created from the distinct seed GUI values.
    let report = create_language_xml(&target, &seed).expect("create language XML");
    assert!(report.created);
    assert_eq!(report.seed_gui_entries, 3);
    assert_eq!(report.added, 3);
    assert_eq!(report.already_present, 0);
    let raw = read_file(&target);
    assert!(raw.starts_with("<?xml version=\"1.0\"?>"));
    assert_eq!(raw.matches("<gui>Close</gui>").count(), 1);
    let created = GuiTranslations::load(&target).expect("load created file");
    assert_eq!(created.len(), 3);
    assert_eq!(created.translate("Close"), "Close");
    assert_eq!(created.translate("It's & fine"), "It's & fine");
    assert_eq!(created.translate(" in menu "), " in menu ");

    // Second run does nothing.
    let report = create_language_xml(&target, &seed).expect("second create");
    assert!(!report.created);
    assert_eq!(report.added, 0);
    assert_eq!(report.already_present, 3);
    assert_eq!(read_file(&target), raw);

    // Existing entries, user translations, extra content and comments are kept;
    // only newly seeded keys are appended.
    let edited = raw
        .replace("<trans>Close</trans>", "<trans>Schließen</trans>")
        .replace(
            "</Translations>",
            "\t<!-- user comment -->\n\t<Item><gui>Custom</gui><trans>Benutzerdefiniert</trans></Item>\n</Translations>",
        );
    write_file(&target, &edited);
    let mut extended_seed = read_file(&seed);
    extended_seed = extended_seed.replace(
        "</Translations>",
        "\t<Item><gui>NewKey</gui><trans>Neu</trans></Item>\n</Translations>",
    );
    write_file(&seed, &extended_seed);
    let report = create_language_xml(&target, &seed).expect("create missing keys");
    assert!(!report.created);
    assert_eq!(report.seed_gui_entries, 4);
    assert_eq!(report.added, 1);
    assert_eq!(report.already_present, 3);
    let raw = read_file(&target);
    assert!(raw.contains("<!-- user comment -->"));
    assert!(raw.contains("<gui>Custom</gui>"));
    assert_eq!(raw.matches("<gui>Close</gui>").count(), 1);
    assert_eq!(raw.matches("<gui>NewKey</gui>").count(), 1);
    let loaded = GuiTranslations::load(&target).expect("load merged file");
    assert_eq!(loaded.translate("Close"), "Schließen");
    assert_eq!(loaded.translate("Custom"), "Benutzerdefiniert");
    assert_eq!(loaded.translate("NewKey"), "NewKey");

    // A bare file (e.g. the empty file created by SETLANG) is rebuilt with the
    // full seed, retaining the declaration and pretty layout.
    let bare = temp.path().join("local").join("trans_fra.xml");
    write_file(
        &bare,
        "<?xml version=\"1.0\"?>\n<Translations>\n</Translations>\n",
    );
    let report = create_language_xml(&bare, &seed).expect("seed bare file");
    assert!(!report.created);
    assert_eq!(report.added, 4);
    assert_eq!(GuiTranslations::load(&bare).unwrap().len(), 4);
    assert_eq!(read_file(&bare).matches("\t<Item>").count(), 4);

    // Structured failures leave existing files intact.
    let missing_seed = temp.path().join("res").join("missing.xml");
    write_file(&target, &edited);
    assert!(matches!(
        create_language_xml(&target, &missing_seed),
        Err(TranslationError::MissingFile(_))
    ));
    assert_eq!(read_file(&target), edited);
    let empty_seed = temp.path().join("res").join("empty_seed.xml");
    write_file(
        &empty_seed,
        "<Translations><Item><trans>x</trans></Item></Translations>",
    );
    assert!(matches!(
        create_language_xml(&target, &empty_seed),
        Err(TranslationError::EmptySeed(_))
    ));
    assert_eq!(read_file(&target), edited);
    let wrong_root = temp.path().join("wrong_root_translations.xml");
    write_file(&wrong_root, "<Other/>");
    assert!(matches!(
        create_language_xml(&wrong_root, &seed),
        Err(TranslationError::UnexpectedRoot { .. })
    ));
    assert_eq!(read_file(&wrong_root), "<Other/>");
}

#[test]
fn reset_language_file_copies_seed_or_rebuilds_atomically() {
    let temp = scratch_dir();
    let res_dir = temp.path().join("res");
    let seed = res_dir.join("trans_ger.xml");
    let seed_content = "<?xml version=\"1.0\"?>\n<Translations>\n\t<Item><gui>Close</gui><trans>Schließen</trans></Item>\n\t<Item><gui>Home</gui><trans>Startseite</trans></Item>\n</Translations>\n";
    write_file(&seed, seed_content);
    let local_dir = temp.path().join("local");
    let local_ger = local_dir.join("trans_ger.xml");
    write_file(
        &local_ger,
        "<Translations><Item><gui>Old</gui><trans>Alt</trans></Item></Translations>",
    );

    // German reset copies the German seed byte-for-byte.
    let report = reset_language_file(&local_ger, &res_dir, Language::German).expect("reset German");
    assert!(report.copied_legacy_seed);
    assert_eq!(report.added, 0);
    assert_eq!(fs::read(&local_ger).unwrap(), seed_content.as_bytes());
    assert_eq!(
        GuiTranslations::load(&local_ger)
            .unwrap()
            .translate("Close"),
        "Schließen"
    );

    // Other languages are rebuilt fresh from the seed; user edits are discarded.
    let local_eng = local_dir.join("trans_eng.xml");
    write_file(
        &local_eng,
        "<?xml version=\"1.0\"?>\n<Translations>\n\t<Item><gui>Close</gui><trans>Edited</trans></Item>\n</Translations>\n",
    );
    let report =
        reset_language_file(&local_eng, &res_dir, Language::English).expect("reset English");
    assert!(!report.copied_legacy_seed);
    assert_eq!(report.added, 2);
    let loaded = GuiTranslations::load(&local_eng).expect("load reset English");
    assert_eq!(loaded.translate("Close"), "Close");
    assert_eq!(loaded.translate("Home"), "Home");
    assert_eq!(read_file(&local_eng).matches("\t<Item>").count(), 2);

    // Resetting a target that does not exist works for non-German languages.
    let local_jpn = local_dir.join("trans_jap.xml");
    let report = reset_language_file(&local_jpn, &res_dir, Language::Japanese).unwrap();
    assert_eq!(report.added, 2);
    assert!(local_jpn.is_file());

    // Missing seed: error and no target destruction.
    let missing_res = temp.path().join("missing_res");
    let before = fs::read(&local_eng).unwrap();
    assert!(matches!(
        reset_language_file(&local_eng, &missing_res, Language::English),
        Err(TranslationError::MissingFile(_))
    ));
    assert_eq!(fs::read(&local_eng).unwrap(), before);
    assert!(matches!(
        reset_language_file(&local_ger, &missing_res, Language::German),
        Err(TranslationError::MissingFile(_))
    ));
    assert_eq!(fs::read(&local_ger).unwrap(), seed_content.as_bytes());

    // Empty seed for a non-German rebuild: error, existing target untouched.
    let empty_res = temp.path().join("empty_res");
    write_file(&empty_res.join("trans_ger.xml"), "<Translations/>");
    assert!(matches!(
        reset_language_file(&local_eng, &empty_res, Language::English),
        Err(TranslationError::EmptySeed(_))
    ));
    assert_eq!(fs::read(&local_eng).unwrap(), before);

    // A malformed German seed is copied literally (the original uses FileCopy).
    let malformed_res = temp.path().join("malformed_res");
    write_file(&malformed_res.join("trans_ger.xml"), "<Translations><Item>");
    let report = reset_language_file(&local_ger, &malformed_res, Language::German).unwrap();
    assert!(report.copied_legacy_seed);
    assert_eq!(read_file(&local_ger), "<Translations><Item>");
}

// ---------------------------------------------------------------------------
// Game text dictionaries
// ---------------------------------------------------------------------------

#[test]
fn game_text_caches_last_wins_cleanup_and_fallbacks() {
    let temp = scratch_dir();
    let cache_dir = temp.path().join("Temp");
    let original = "\u{FEFF}GUID->Header line\r\n\
2->Coal &amp; Coke\r\n\
10->Description Ten\r\n\
11->Included -> Text\r\n\
12->Has\u{200B}Zero\u{200B}Width<br/>and<br />break<br>end\r\n\
0->zero key\r\n\
-1->negative key\r\n\
abc->non numeric key\r\n\
13->\r\n\
14->&amp; raw\r\n\
10->Original duplicate later\r\n\
15->No trailing newline";
    write_file(&cache_dir.join("texts_original.cache"), original);
    write_file(
        &cache_dir.join("texts_german.cache"),
        "2->Kohle & Koks\r\n10->Beschreibung Zehn\r\n15->Fünfzehn\r\n2->Kohle (später)",
    );

    let dictionary =
        GameTextDictionary::from_caches(&cache_dir, &game_language("german")).expect("load caches");
    // Current language: last valid line wins, values cleaned.
    assert_eq!(dictionary.len(), 3);
    assert_eq!(dictionary.text_for_id("2"), "Kohle (später)");
    assert_eq!(dictionary.text_for_id("10"), "Beschreibung Zehn");
    assert_eq!(dictionary.text_for_id("15"), "Fünfzehn");
    assert_eq!(dictionary.get("2"), Some("Kohle (später)"));
    assert!(dictionary.contains_key("2"));
    assert!(!dictionary.contains_key("11"));
    // Missing current-language keys fall back to the raw ID, not English.
    assert_eq!(dictionary.text_for_id("11"), "11");
    assert_eq!(dictionary.text_for_id("12"), "12");
    assert_eq!(dictionary.text_for_id("0"), "");
    assert_eq!(dictionary.text_for_id(""), "");
    assert_eq!(dictionary.text_for_id("999"), "999");

    // Original cache: explicit header/invalid lines skipped, duplicates last-wins,
    // text may contain "->", "-" etc., U+200B and br variants removed, literal
    // "&amp;" is preserved (entities were already decoded when the cache was made).
    assert_eq!(dictionary.original_len(), 7);
    assert_eq!(dictionary.original_text("2"), Some("Coal &amp; Coke"));
    assert_eq!(
        dictionary.original_text("10"),
        Some("Original duplicate later")
    );
    assert_eq!(dictionary.original_text("11"), Some("Included -> Text"));
    assert_eq!(
        dictionary.original_text("12"),
        Some("HasZeroWidthandbreakend")
    );
    assert_eq!(dictionary.original_text("13"), Some(""));
    assert_eq!(dictionary.original_text("14"), Some("&amp; raw"));
    assert_eq!(dictionary.original_text("15"), Some("No trailing newline"));
    assert_eq!(dictionary.original_text("0"), None);
    assert_eq!(dictionary.original_text("-1"), None);
    assert_eq!(dictionary.original_text("999"), None);

    // Missing language cache -> fall back to the original texts instead of IDs.
    let fallback_dir = temp.path().join("fallback");
    write_file(&fallback_dir.join("texts_original.cache"), original);
    let fallback =
        GameTextDictionary::from_caches(&fallback_dir, &game_language("english")).unwrap();
    assert_eq!(fallback.len(), 7);
    assert_eq!(fallback.text_for_id("2"), "Coal &amp; Coke");
    assert_eq!(fallback.text_for_id("10"), "Original duplicate later");
    assert_eq!(fallback.text_for_id("11"), "Included -> Text");

    // Empty language cache -> same fallback.
    let empty_lang_dir = temp.path().join("empty_lang");
    write_file(&empty_lang_dir.join("texts_original.cache"), original);
    write_file(&empty_lang_dir.join("texts_english.cache"), "");
    let fallback =
        GameTextDictionary::from_caches(&empty_lang_dir, &game_language("english")).unwrap();
    assert_eq!(fallback.len(), 7);
    assert_eq!(fallback.text_for_id("2"), "Coal &amp; Coke");

    // Language cache with only invalid lines -> same fallback.
    let junk_lang_dir = temp.path().join("junk_lang");
    write_file(&junk_lang_dir.join("texts_original.cache"), original);
    write_file(
        &junk_lang_dir.join("texts_english.cache"),
        "garbage line\r\nno arrow\r\n0->zero\r\n",
    );
    let fallback =
        GameTextDictionary::from_caches(&junk_lang_dir, &game_language("english")).unwrap();
    assert_eq!(fallback.len(), 7);
    assert_eq!(fallback.text_for_id("2"), "Coal &amp; Coke");

    // A language cache with valid entries replaces the original texts.
    let good_lang_dir = temp.path().join("good_lang");
    write_file(&good_lang_dir.join("texts_original.cache"), original);
    write_file(
        &good_lang_dir.join("texts_english.cache"),
        "2->Coal & Coke\r\n2->Coal update\r\n",
    );
    let good = GameTextDictionary::from_caches(&good_lang_dir, &game_language("english")).unwrap();
    assert_eq!(good.len(), 1);
    assert_eq!(good.text_for_id("2"), "Coal update");
    assert_eq!(good.text_for_id("10"), "10");
    assert_eq!(good.original_len(), 7);

    // Windows-1252 fallback for undeclared legacy bytes.
    let cp1252_dir = temp.path().join("cp1252");
    fs::create_dir_all(&cp1252_dir).unwrap();
    fs::write(cp1252_dir.join("texts_original.cache"), b"2->Caf\xe9\r\n").unwrap();
    let cp1252 = GameTextDictionary::from_caches(&cp1252_dir, &game_language("english")).unwrap();
    assert_eq!(cp1252.text_for_id("2"), "Café");
    assert_eq!(cp1252.original_text("2"), Some("Café"));

    // UTF-8 BOM in the cache is stripped.
    let bom_dir = temp.path().join("bom");
    fs::create_dir_all(&bom_dir).unwrap();
    let mut bom_bytes = vec![0xEF, 0xBB, 0xBF];
    bom_bytes.extend_from_slice("2->Kaffee\r\n".as_bytes());
    fs::write(bom_dir.join("texts_original.cache"), bom_bytes).unwrap();
    let bom = GameTextDictionary::from_caches(&bom_dir, &game_language("english")).unwrap();
    assert_eq!(bom.text_for_id("2"), "Kaffee");

    // Missing and empty original caches are structured errors (AutoIt exited).
    let missing_dir = temp.path().join("missing_cache");
    fs::create_dir_all(&missing_dir).unwrap();
    assert!(matches!(
        GameTextDictionary::from_caches(&missing_dir, &game_language("english")),
        Err(TranslationError::MissingTextCache(_))
    ));
    let empty_dir = temp.path().join("empty_cache");
    fs::create_dir_all(&empty_dir).unwrap();
    fs::write(empty_dir.join("texts_original.cache"), b"").unwrap();
    assert!(matches!(
        GameTextDictionary::from_caches(&empty_dir, &game_language("english")),
        Err(TranslationError::EmptyTextCache(_))
    ));
}

#[test]
fn text_cache_resolution_handles_canonical_and_legacy_casing() {
    let temp = scratch_dir();

    // Canonical cache names use the $G_LANG_NAMES spelling written by
    // CreateCache.exe / modtool-anno::cache; unknown retail languages keep the
    // lower-case name.
    let canonical_pairs = [
        ("english", "texts_English.cache"),
        ("german", "texts_German.cache"),
        ("french", "texts_French.cache"),
        ("italian", "texts_Italian.cache"),
        ("chinese", "texts_Chinese.cache"),
        ("japanese", "texts_Japanese.cache"),
        ("korean", "texts_Korean.cache"),
        ("polish", "texts_Polish.cache"),
        ("russian", "texts_Russian.cache"),
        ("spanish", "texts_Spanish.cache"),
        ("taiwanese", "texts_Taiwanese.cache"),
        ("brazilian", "texts_brazilian.cache"),
    ];
    for (name, canonical) in canonical_pairs {
        let language = game_language(name);
        assert_eq!(language.canonical_cache_file_name(), canonical);
        assert_eq!(
            language.cache_file_name(),
            format!("texts_{}.cache", language.as_str())
        );
    }

    // Canonical-cased Temp/texts_German.cache is found when German is
    // requested (GameLanguage lower-cases its input internally).
    let canonical_dir = temp.path().join("canonical");
    let original = "2->Coal\r\n10->Ten\r\n";
    write_file(&canonical_dir.join("texts_original.cache"), original);
    write_file(&canonical_dir.join("texts_German.cache"), "2->Kohle\r\n");
    let german = GameLanguage::new("GERMAN").expect("valid language");
    assert_eq!(german.as_str(), "german");
    let found = resolve_cache_file(&canonical_dir, &german).expect("canonical cache found");
    assert_eq!(found, canonical_dir.join("texts_German.cache"));
    assert_eq!(
        found.file_name().and_then(|name| name.to_str()),
        Some("texts_German.cache")
    );
    let dictionary = GameTextDictionary::from_caches(&canonical_dir, &german).expect("load caches");
    assert_eq!(dictionary.text_for_id("2"), "Kohle");
    assert_eq!(dictionary.original_text("2"), Some("Coal"));

    // Legacy lower-case text cache files are still accepted.
    let legacy_dir = temp.path().join("legacy");
    write_file(&legacy_dir.join("texts_original.cache"), original);
    write_file(
        &legacy_dir.join("texts_english.cache"),
        "2->Coal legacy\r\n",
    );
    let english = game_language("english");
    let found = resolve_cache_file(&legacy_dir, &english).expect("legacy cache found");
    assert_eq!(found, legacy_dir.join("texts_english.cache"));
    let dictionary =
        GameTextDictionary::from_caches(&legacy_dir, &english).expect("load legacy cache");
    assert_eq!(dictionary.text_for_id("2"), "Coal legacy");

    // Any other ASCII casing is found as a compatibility fallback; the
    // actual on-disk spelling is returned.
    let mixed_dir = temp.path().join("mixed");
    write_file(&mixed_dir.join("texts_original.cache"), original);
    write_file(&mixed_dir.join("TEXTS_FRENCH.CACHE"), "2->Charbon\r\n");
    let french = game_language("french");
    let found = resolve_cache_file(&mixed_dir, &french).expect("mixed-case cache found");
    assert_eq!(found, mixed_dir.join("TEXTS_FRENCH.CACHE"));
    let dictionary =
        GameTextDictionary::from_caches(&mixed_dir, &french).expect("load mixed-case cache");
    assert_eq!(dictionary.text_for_id("2"), "Charbon");

    // Original cache resolution is ASCII-case-insensitive too, and unknown
    // retail language caches keep their legacy lower-case name.
    let mixed_original_dir = temp.path().join("mixed_original");
    write_file(&mixed_original_dir.join("TEXTS_ORIGINAL.CACHE"), original);
    write_file(
        &mixed_original_dir.join("texts_brazilian.cache"),
        "2->Carvão\r\n",
    );
    let brazilian = GameLanguage::new("brazilian").expect("retail language");
    let found = resolve_cache_file(&mixed_original_dir, &brazilian).expect("retail cache found");
    assert_eq!(found, mixed_original_dir.join("texts_brazilian.cache"));
    let dictionary =
        GameTextDictionary::from_caches(&mixed_original_dir, &brazilian).expect("load caches");
    assert_eq!(dictionary.text_for_id("2"), "Carvão");

    // Missing language cache: None and fallback to the original texts.
    // Directories and similarly named non-cache files are ignored.
    let missing_lang_dir = temp.path().join("missing_lang");
    write_file(&missing_lang_dir.join("texts_original.cache"), original);
    fs::create_dir_all(missing_lang_dir.join("texts_English.cache")).unwrap();
    write_file(&missing_lang_dir.join("texts_english.xml"), "<Texts/>");
    assert_eq!(resolve_cache_file(&missing_lang_dir, &english), None);
    let fallback =
        GameTextDictionary::from_caches(&missing_lang_dir, &english).expect("fallback caches");
    assert_eq!(fallback.text_for_id("2"), "Coal");

    // Missing cache directory: None, and a missing original cache is still a
    // structured error even when the language cache exists.
    let absent_dir = temp.path().join("absent");
    assert_eq!(resolve_cache_file(&absent_dir, &german), None);
    assert!(matches!(
        GameTextDictionary::from_caches(&absent_dir, &german),
        Err(TranslationError::MissingTextCache(_))
    ));
    let no_original = temp.path().join("no_original");
    write_file(&no_original.join("texts_German.cache"), "2->Kohle\r\n");
    assert!(matches!(
        GameTextDictionary::from_caches(&no_original, &german),
        Err(TranslationError::MissingTextCache(_))
    ));
}

#[test]
fn game_text_xml_cleanup_lookups_and_dictionary_updates() {
    let temp = scratch_dir();
    let xml_path = temp.path().join("texts_english.xml");
    write_file(
        &xml_path,
        r#"<TextExport>
  <Texts>
    <Text><GUID>1010052</GUID><Text>Farmer &amp; Workforce</Text></Text>
    <Text><GUID>100</GUID><Text>Line one&lt;br/&gt;Line two&lt;br /&gt;Line three&lt;br&gt;Line four</Text></Text>
    <Text><GUID>200</GUID><Text>Zero&#8203;Width</Text></Text>
    <Text><GUID>300</GUID><Text>Literal &amp;amp; entity</Text></Text>
    <Text><GUID>400</GUID><Text>Old value</Text></Text>
    <Text><GUID>400</GUID><Text>New value</Text></Text>
    <Text><GUID>500</GUID><Text>  Spaced  </Text></Text>
    <Text><GUID>700</GUID><Text>Some/Name.xml</Text></Text>
    <Text><GUID>600</GUID></Text>
    <Text><GUID></GUID><Text>empty guid</Text></Text>
  </Texts>
</TextExport>
"#,
    );
    let mut dictionary = GameTextDictionary::new();
    let report = dictionary
        .load_game_texts_xml(&xml_path)
        .expect("load game texts XML");
    assert_eq!(report.entries_read, 8);
    assert_eq!(report.skipped, 2);
    assert_eq!(dictionary.len(), 7);
    assert_eq!(dictionary.original_len(), 7);
    assert_eq!(dictionary.text_for_id("1010052"), "Farmer & Workforce");
    assert_eq!(
        dictionary.text_for_id("100"),
        "Line oneLine twoLine threeLine four"
    );
    assert!(!dictionary.text_for_id("100").contains("<br"));
    assert_eq!(dictionary.text_for_id("200"), "ZeroWidth");
    // &amp;amp; decodes once to the literal text "&amp;", which must not be
    // replaced again (the legacy TEXTFORID &amp; replacement was a bug).
    assert_eq!(dictionary.text_for_id("300"), "Literal &amp; entity");
    assert_eq!(
        dictionary.original_text("300"),
        Some("Literal &amp; entity")
    );
    // Later duplicate GUIDs win.
    assert_eq!(dictionary.text_for_id("400"), "New value");
    assert_eq!(dictionary.original_text("400"), Some("New value"));
    // Whitespace in text values is preserved.
    assert_eq!(dictionary.text_for_id("500"), "  Spaced  ");
    assert_eq!(dictionary.text_for_id("600"), "600");
    assert_eq!(dictionary.text_for_id("0"), "");
    assert_eq!(dictionary.text_for_id(""), "");
    assert_eq!(dictionary.text_for_id("777"), "777");
    assert_eq!(dictionary.get("400"), Some("New value"));
    assert!(dictionary.contains_key("400"));
    assert!(!dictionary.contains_key("600"));

    // TEXTFORID's $CLEAN=1/$CLEAN=2 modes; misses are not cleaned. CLEANSTRING
    // maps '.' to '_' before its (dead) ".xml" removal, so ".xml" stays as
    // "_xml" in every mode (AutoIt 44146/44150/44170).
    assert_eq!(dictionary.text_for_id("700"), "Some/Name.xml");
    assert_eq!(
        dictionary.text_for_id_clean("700", CleanStringMode::Lower),
        "some_name_xml"
    );
    assert_eq!(
        dictionary.text_for_id_clean("700", CleanStringMode::KeepCase),
        "Some-Name_xml"
    );
    assert_eq!(
        dictionary.text_for_id_clean("700", CleanStringMode::Other),
        "Some-Name_xml"
    );
    assert_eq!(
        dictionary.text_for_id_clean("missing", CleanStringMode::Lower),
        "missing"
    );
    assert_eq!(
        dictionary.text_for_id_clean("0", CleanStringMode::Lower),
        ""
    );

    // TEXTSFORIDS: whitespace stripping, joining, raw-ID fallback for unknown
    // keys, skipping "0"/empty tokens, and no double-decoding.
    assert_eq!(
        dictionary.texts_for_ids("1010052;100"),
        "Farmer & Workforce;Line oneLine twoLine threeLine four"
    );
    assert_eq!(
        dictionary.texts_for_ids(" 1010052 ; 777 ; 0 ; ; 200 "),
        "Farmer & Workforce;777;ZeroWidth"
    );
    assert_eq!(dictionary.texts_for_ids("300"), "Literal &amp; entity");
    assert_eq!(
        dictionary.texts_for_ids("100;100"),
        "Line oneLine twoLine threeLine four;Line oneLine twoLine threeLine four"
    );
    assert_eq!(dictionary.texts_for_ids(""), "");
    assert_eq!(dictionary.texts_for_ids("   \t\r\n "), "");
    assert_eq!(dictionary.texts_for_ids(";"), "");

    // ADDTEXT replaces/adds.
    let before = dictionary.len();
    dictionary.add_text("800", "A & B");
    assert_eq!(dictionary.text_for_id("800"), "A & B");
    let after_add = dictionary.len();
    assert_eq!(after_add, before + 1);
    dictionary.add_text("800", "C");
    assert_eq!(dictionary.text_for_id("800"), "C");
    assert_eq!(dictionary.len(), after_add);
    dictionary.add_text("0", "zero text");
    assert_eq!(dictionary.text_for_id("0"), "zero text");
    dictionary.add_text("0", "");
    assert_eq!(dictionary.text_for_id("0"), "");

    // ADDTHISTEXT stores name and description under their GUIDs.
    dictionary.add_this_text("900", "901", "Object", "Description");
    assert_eq!(dictionary.text_for_id("900"), "Object");
    assert_eq!(dictionary.text_for_id("901"), "Description");
    dictionary.add_this_text("900", "901", "Replaced", "New desc");
    assert_eq!(dictionary.text_for_id("900"), "Replaced");
    assert_eq!(dictionary.text_for_id("901"), "New desc");
    assert_eq!(dictionary.original_text("900"), None);

    // OBJTOLANGDICT: guid -> object name, desc guid -> description, and
    // chain GUID -> object name when Int(chain) > 0.
    dictionary.obj_to_lang_dict("D", "N", "1400000009", "1400000001", "1400000002");
    assert_eq!(dictionary.text_for_id("1400000001"), "N");
    assert_eq!(dictionary.text_for_id("1400000002"), "D");
    assert_eq!(dictionary.text_for_id("1400000009"), "N");
    let length_after_chain = dictionary.len();
    dictionary.obj_to_lang_dict("D2", "N2", "0", "1400000003", "1400000004");
    assert_eq!(dictionary.text_for_id("1400000003"), "N2");
    assert_eq!(dictionary.text_for_id("1400000004"), "D2");
    assert_eq!(dictionary.get("0"), Some("")); // from add_text("0", "") above
    assert_eq!(dictionary.len(), length_after_chain + 2);
}

#[test]
fn text_cleanup_and_clean_string_helpers() {
    // br variants: <br/>, <br />, <br>, case and whitespace variants; other
    // tags/text are untouched. The retail files use &lt;br /&gt;, which the
    // original cleanup missed.
    assert_eq!(
        strip_br_markup("A<br/>B<br />C<br>D<BR />E<br  />F"),
        "ABCDEF"
    );
    assert_eq!(
        strip_br_markup("A</br>B<brx>C< b >D"),
        "A</br>B<brx>C< b >D"
    );
    assert_eq!(
        strip_br_markup("plain text & entities"),
        "plain text & entities"
    );
    assert_eq!(
        txt_correct_strange_hex("Zero\u{200B}Width\u{200B}"),
        "ZeroWidth"
    );
    assert_eq!(clean_game_text("A\u{200B}<br />B<br/>C"), "ABC");
    // clean_game_text does not decode XML entities; the DOM does that once.
    assert_eq!(clean_game_text("A &amp; B &#8203;"), "A &amp; B &#8203;");

    // CLEANSTRING (44131–44182): '.' is replaced by '_' at 44146 before the
    // ".xml" removal at 44150/44170, so that removal is dead and a ".xml"
    // suffix survives as "_xml" in Lower ($LOW=1), KeepCase ($LOW=2) and
    // Other ($LOW=0) modes (parity with editors.rs deviation 17).
    assert_eq!(
        clean_string("My Fancy Icon.xml", CleanStringMode::Lower),
        "my_fancy_icon_xml"
    );
    assert_eq!(
        clean_string("Ärger/Über?*", CleanStringMode::Lower),
        "aerger_ueber"
    );
    assert_eq!(
        clean_string("Café „Name“.xml", CleanStringMode::Lower),
        "cafe_name_xml"
    );
    assert_eq!(
        clean_string("Ärger Über.xml", CleanStringMode::KeepCase),
        "Aerger Ueber_xml"
    );
    assert_eq!(
        clean_string("Some/Name.xml", CleanStringMode::KeepCase),
        "Some-Name_xml"
    );
    assert_eq!(
        clean_string("a/b*c?.xml", CleanStringMode::Other),
        "a-bc_xml"
    );
    assert_eq!(clean_string("中文", CleanStringMode::Lower), "__");
    assert_eq!(clean_string("", CleanStringMode::Lower), "");
    assert_eq!(clean_string("A.B.xml", CleanStringMode::Lower), "a_b_xml");
    assert_eq!(clean_string("plain", CleanStringMode::KeepCase), "plain");
}

#[test]
fn clean_string_modes_keep_xml_and_match_autoit_order() {
    // CLEANSTRING maps '.' -> '_' at 44146 before StringReplace(..., ".xml",
    // "") at 44150/44170, so that removal is dead and a .xml/.XML suffix
    // survives as _xml/_XML in every mode.
    assert_eq!(
        clean_string("Farm.Icon.XML", CleanStringMode::Lower),
        "farm_icon_xml"
    );
    assert_eq!(
        clean_string("Farm.XML", CleanStringMode::KeepCase),
        "Farm_XML"
    );
    assert_eq!(clean_string("Farm.xml", CleanStringMode::Other), "Farm_xml");
    assert_eq!(clean_string("x.xml", CleanStringMode::Lower), "x_xml");
    assert_eq!(clean_string("x.xml", CleanStringMode::KeepCase), "x_xml");
    assert_eq!(clean_string("x.xml", CleanStringMode::Other), "x_xml");

    // The generic punctuation table (44132–44147) is identical in all modes:
    // | ? \ „ “ " * ' < = > : , are deleted; / -> -, @ and . -> _.
    let punctuation = "A|B?C\\D/E@F*G\"H'I<J=K>L:M,N„O“";
    assert_eq!(
        clean_string(punctuation, CleanStringMode::Other),
        "ABCD-E_FGHIJKLMNO"
    );
    assert_eq!(
        clean_string(punctuation, CleanStringMode::Lower),
        "abcd_e_fghijklmno"
    );
    assert_eq!(
        clean_string(punctuation, CleanStringMode::KeepCase),
        "ABCD-E_FGHIJKLMNO"
    );

    // Lower ($LOW = 1): space -> _, umlaut/é transliteration, lower-case,
    // then every character outside [0-9a-z_] becomes _.
    assert_eq!(
        clean_string("ÄÖÜäöüßé", CleanStringMode::Lower),
        "aeoeueaeoeuesse"
    );
    assert_eq!(
        clean_string("ÄPFEL 2.XML", CleanStringMode::Lower),
        "aepfel_2_xml"
    );
    assert_eq!(clean_string("Name ", CleanStringMode::Lower), "name_");
    assert_eq!(clean_string("  Name  ", CleanStringMode::Lower), "__name__");
    assert_eq!(clean_string("É", CleanStringMode::Lower), "_");
    assert_eq!(clean_string("中文", CleanStringMode::Lower), "__");

    // KeepCase ($LOW = 2): punctuation table + umlauts/é; keeps case, spaces,
    // trailing spaces and all other characters (no ASCII sanitisation).
    assert_eq!(
        clean_string("ÄÖÜäöüßé.xml", CleanStringMode::KeepCase),
        "AeOeUeaeoeuesse_xml"
    );
    assert_eq!(
        clean_string("Ärger Über.xml", CleanStringMode::KeepCase),
        "Aerger Ueber_xml"
    );
    assert_eq!(clean_string("Name ", CleanStringMode::KeepCase), "Name ");
    assert_eq!(
        clean_string("  Name  ", CleanStringMode::KeepCase),
        "  Name  "
    );
    assert_eq!(clean_string("É", CleanStringMode::KeepCase), "É");
    assert_eq!(clean_string("中文", CleanStringMode::KeepCase), "中文");

    // Other ($LOW = 0 or any value outside 1/2): generic table only.
    assert_eq!(
        clean_string("Ärger Über.xml", CleanStringMode::Other),
        "Ärger Über_xml"
    );
    assert_eq!(clean_string("A B", CleanStringMode::Other), "A B");
    assert_eq!(clean_string("Name ", CleanStringMode::Other), "Name ");
    assert_eq!(clean_string("ÄÖÜ", CleanStringMode::Other), "ÄÖÜ");

    // Empty strings stay empty in every mode.
    assert_eq!(clean_string("", CleanStringMode::Lower), "");
    assert_eq!(clean_string("", CleanStringMode::KeepCase), "");
    assert_eq!(clean_string("", CleanStringMode::Other), "");
}

#[test]
fn read_mod_lang_text_fixes_duplicates_placeholders_and_used_guids() {
    let temp = scratch_dir();
    let mod_root = temp.path().join("mods").join("MyMod");
    let file = mod_gui_dir(&mod_root).join("texts_english.xml");
    write_file(
        &file,
        r#"<ModOps>
  <ModOp Type="add" Path="/TextExport/Texts">
    <Text>
      <GUID>100</GUID>
      <Text>Base &amp; Text</Text>
    </Text>
    <Text>
      <GUID>200</GUID>
      <Text>[AssetData(100) Text]</Text>
    </Text>
    <Text>
      <GUID>300</GUID>
      <Text>Prefix [AssetData(1010052) Text] middle [AssetData(100) Text] suffix</Text>
    </Text>
    <Text>
      <GUID>400</GUID>
      <Text>First value</Text>
    </Text>
    <Text>
      <GUID>400</GUID>
      <Text>Second value</Text>
    </Text>
    <Text>
      <GUID>500</GUID>
      <Text>With&#8203;zero&lt;br/&gt;and&lt;br /&gt;br</Text>
    </Text>
    <Text>
      <GUID>600</GUID>
      <Text>[AssetData(999) Text]</Text>
    </Text>
    <Text>
      <GUID>700</GUID>
    </Text>
    <Text>
      <Text>No guid</Text>
    </Text>
    <Text>
      <GUID>1400000001</GUID>
      <Text>Mod text</Text>
    </Text>
    <Text>
      <GUID>1400000001</GUID>
      <Text>Mod text 2</Text>
    </Text>
    <Text>
      <GUID> 1400000002 </GUID>
      <Text>Trimmed key</Text>
    </Text>
  </ModOp>
</ModOps>
"#,
    );
    let mut dictionary = GameTextDictionary::new();
    dictionary.add_text("1010052", "Farmer");
    dictionary.add_text("100", "Overridden base");
    let report = dictionary
        .read_mod_lang_text_file(&file)
        .expect("read mod language file");
    assert!(report.loaded);
    assert_eq!(report.entries_updated, 10);
    assert_eq!(report.skipped_entries, 2);
    assert_eq!(report.replaced_existing, 3);
    assert_eq!(report.asset_data_replaced, 4);
    assert_eq!(
        report.used_guids,
        vec!["1400000001".to_owned(), "1400000002".to_owned()]
    );

    assert_eq!(dictionary.text_for_id("100"), "Base & Text");
    // Placeholders resolve against the dictionary at that point in the file.
    assert_eq!(dictionary.text_for_id("200"), "Base & Text");
    assert_eq!(
        dictionary.text_for_id("300"),
        "Prefix Farmer middle Base & Text suffix"
    );
    // Duplicate GUIDs use each Item's own <Text>; the later entry wins.
    assert_eq!(dictionary.text_for_id("400"), "Second value");
    // Cleanup applies to mod text too (zero-width + all br variants).
    assert_eq!(dictionary.text_for_id("500"), "Withzeroandbr");
    assert_eq!(dictionary.text_for_id("600"), "999");
    // GUID keys are trimmed.
    assert_eq!(dictionary.text_for_id("1400000001"), "Mod text 2");
    assert_eq!(dictionary.text_for_id("1400000002"), "Trimmed key");
    assert_eq!(dictionary.original_len(), 0);

    // Missing file: not loaded, no error (normal for a mod without texts).
    let before = dictionary.len();
    let missing = dictionary
        .read_mod_lang_text_file(&temp.path().join("absent.xml"))
        .unwrap();
    assert!(!missing.loaded);
    assert_eq!(missing.entries_updated, 0);
    assert_eq!(dictionary.len(), before);

    // Empty but valid ModOps file: loaded with zero entries (fixed return code).
    let empty_file = temp.path().join("empty_mod_texts.xml");
    write_file(&empty_file, "<ModOps/>");
    let empty = dictionary.read_mod_lang_text_file(&empty_file).unwrap();
    assert!(empty.loaded);
    assert_eq!(empty.entries_updated, 0);

    // Default-path wrapper uses <mod>/data/config/gui/texts_<game>.xml.
    let default_mod = temp.path().join("DefaultMod");
    write_file(
        &mod_gui_dir(&default_mod).join("texts_english.xml"),
        "<ModOps><ModOp Type=\"add\" Path=\"/TextExport/Texts\"><Text><GUID>1000</GUID><Text>Default path</Text></Text></ModOp></ModOps>",
    );
    let mut default_dict = GameTextDictionary::new();
    let report = default_dict
        .read_mod_lang_text(&default_mod, &game_language("english"))
        .unwrap();
    assert!(report.loaded);
    assert_eq!(default_dict.text_for_id("1000"), "Default path");
}

// ---------------------------------------------------------------------------
// Mod language save/update helpers
// ---------------------------------------------------------------------------

#[test]
fn save_language_files_format_escaping_and_dictionary_update() {
    let temp = scratch_dir();
    let mut dictionary = GameTextDictionary::new();
    dictionary.add_text("1010052", "Farmer Workforce");
    dictionary.add_text("1400000100", "Object");
    let gui_dir = temp
        .path()
        .join("new_mods")
        .join("_MyMod")
        .join("data")
        .join("config")
        .join("gui");

    let input = SaveLanguageInput::new(
        "Desc & <more>",
        "Name & <name>",
        "1400000009",
        "1010052",
        "1400000001",
        "1400000002",
    );
    let report = dictionary
        .save_languages_in_dir(&gui_dir, &input)
        .expect("save all languages");
    assert_eq!(report.entries_per_file, 3);
    assert_eq!(report.files.len(), 11);
    let expected_names: Vec<PathBuf> = Language::ALL
        .into_iter()
        .map(|language| gui_dir.join(language.text_file_name()))
        .collect();
    assert_eq!(report.files, expected_names);
    for path in &expected_names {
        assert!(path.is_file(), "missing {}", path.display());
    }

    let expected = "<ModOps>\r\n  <ModOp Type=\"add\" Path=\"/TextExport/Texts\">\r\n\
\x20\x20\x20\x20<Text>\r\n      <GUID>1400000009</GUID>\r\n      <Text>Farmer Workforce</Text>\r\n    </Text>\r\n\
\x20\x20\x20\x20<Text>\r\n      <GUID>1400000001</GUID>\r\n      <Text>Name &amp; &lt;name&gt;</Text>\r\n    </Text>\r\n\
\x20\x20\x20\x20<Text>\r\n      <GUID>1400000002</GUID>\r\n      <Text>Desc &amp; &lt;more&gt;</Text>\r\n    </Text>\r\n\
\x20\x20</ModOp>\r\n</ModOps>";
    assert_eq!(read_file(&gui_dir.join("texts_english.xml")), expected);
    assert_eq!(read_file(&gui_dir.join("texts_taiwanese.xml")), expected);
    assert_mod_entries(
        &gui_dir.join("texts_german.xml"),
        &[
            ("1400000009", "Farmer Workforce"),
            ("1400000001", "Name & <name>"),
            ("1400000002", "Desc & <more>"),
        ],
    );
    for path in &expected_names {
        assert_mod_entries(
            path,
            &[
                ("1400000009", "Farmer Workforce"),
                ("1400000001", "Name & <name>"),
                ("1400000002", "Desc & <more>"),
            ],
        );
    }

    // OBJTOLANGDICT ran after writing.
    assert_eq!(dictionary.text_for_id("1400000001"), "Name & <name>");
    assert_eq!(dictionary.text_for_id("1400000002"), "Desc & <more>");
    assert_eq!(dictionary.text_for_id("1400000009"), "Name & <name>");
    assert_eq!(dictionary.original_len(), 0);

    // Empty description and below-threshold GUIDs are omitted; the dictionary
    // still receives guid/desc_guid entries (OBJTOLANGDICT runs unconditionally).
    let second = SaveLanguageInput::new("", "Only name", "", "", "1400000003", "1400000004");
    let report = dictionary
        .save_languages_in_dir(&gui_dir, &second)
        .expect("save second");
    assert_eq!(report.entries_per_file, 1);
    assert_eq!(report.files.len(), 11);
    assert_eq!(
        read_file(&gui_dir.join("texts_french.xml")),
        "<ModOps>\r\n  <ModOp Type=\"add\" Path=\"/TextExport/Texts\">\r\n    <Text>\r\n      <GUID>1400000003</GUID>\r\n      <Text>Only name</Text>\r\n    </Text>\r\n  </ModOp>\r\n</ModOps>"
    );
    assert_eq!(dictionary.text_for_id("1400000003"), "Only name");
    assert!(dictionary.contains_key("1400000004"));
    assert_eq!(dictionary.text_for_id("1400000004"), "");

    // No standard entries at all (all below the threshold / empty): an empty
    // ModOp is still written, exactly like SAVELANGUAGE's header/footer.
    let third = SaveLanguageInput::new("Some desc", "Some name", "100", "1010052", "101", "102");
    let report = dictionary
        .save_languages_in_dir(&gui_dir, &third)
        .expect("save empty");
    assert_eq!(report.entries_per_file, 0);
    let empty_expected =
        "<ModOps>\r\n  <ModOp Type=\"add\" Path=\"/TextExport/Texts\">\r\n  </ModOp>\r\n</ModOps>";
    for language in Language::ALL {
        assert_eq!(
            read_file(&gui_dir.join(language.text_file_name())),
            empty_expected
        );
    }
    // OBJTOLANGDICT maps guid/desc_guid even below the base threshold, and the
    // chain mapping only when Int(chain_guid) > 0.
    assert_eq!(dictionary.text_for_id("101"), "Some name");
    assert_eq!(dictionary.text_for_id("102"), "Some desc");
    // Int(chain_guid) > 0 maps the chain even though the chain GUID is below
    // $G_BASEGUIDLOWEST (so no chain entry was written to the files).
    assert_eq!(dictionary.get("100"), Some("Some name"));

    // Extra entries (vehicle skin branch) are appended after the standard ones.
    let extra = [("1400000005", "Skin & <desc>"), ("1400000006", "Zweite")];
    let extra_input = SaveLanguageInput::new("D", "N", "", "", "1400000007", "1400000008")
        .with_extra_entries(&extra);
    let report = dictionary
        .save_languages_in_dir(&gui_dir, &extra_input)
        .expect("save with extras");
    assert_eq!(report.entries_per_file, 4);
    assert_mod_entries(
        &gui_dir.join("texts_spanish.xml"),
        &[
            ("1400000007", "N"),
            ("1400000008", "D"),
            ("1400000005", "Skin & <desc>"),
            ("1400000006", "Zweite"),
        ],
    );
}

#[test]
fn save_language_file_single_with_extras_and_no_dictionary_update() {
    let temp = scratch_dir();
    let mut dictionary = GameTextDictionary::new();
    dictionary.add_text("1500000000", "Chain product");
    let target = temp
        .path()
        .join("out")
        .join("nested")
        .join("texts_custom.xml");
    let extras = [("1500000001", "Skin A & B")];
    let input = SaveLanguageInput::new(
        "Description",
        "Object",
        "1500000009",
        "1500000000",
        "1500000002",
        "1500000003",
    )
    .with_extra_entries(&extras);
    let count = dictionary
        .save_language_file(&target, &input)
        .expect("save single file");
    assert_eq!(count, 4);
    let expected = "<ModOps>\r\n  <ModOp Type=\"add\" Path=\"/TextExport/Texts\">\r\n\
\x20\x20\x20\x20<Text>\r\n      <GUID>1500000009</GUID>\r\n      <Text>Chain product</Text>\r\n    </Text>\r\n\
\x20\x20\x20\x20<Text>\r\n      <GUID>1500000002</GUID>\r\n      <Text>Object</Text>\r\n    </Text>\r\n\
\x20\x20\x20\x20<Text>\r\n      <GUID>1500000003</GUID>\r\n      <Text>Description</Text>\r\n    </Text>\r\n\
\x20\x20\x20\x20<Text>\r\n      <GUID>1500000001</GUID>\r\n      <Text>Skin A &amp; B</Text>\r\n    </Text>\r\n\
\x20\x20</ModOp>\r\n</ModOps>";
    assert_eq!(read_file(&target), expected);
    assert_mod_entries(
        &target,
        &[
            ("1500000009", "Chain product"),
            ("1500000002", "Object"),
            ("1500000003", "Description"),
            ("1500000001", "Skin A & B"),
        ],
    );
    // SAVELANGUAGE writes files only; SAVELANGUAGES is the function that
    // updates the dictionary, so none of these entries were added here.
    assert_eq!(dictionary.len(), 1);
    assert_eq!(dictionary.get("1500000002"), None);
    assert_eq!(dictionary.get("1500000009"), None);

    // Unknown output GUID: TEXTFORID falls back to the raw GUID for the chain text.
    let fallback_target = temp.path().join("out").join("texts_unknown.xml");
    let input = SaveLanguageInput::new("", "Object", "1500000009", "999999", "1500000002", "");
    let count = dictionary
        .save_language_file(&fallback_target, &input)
        .expect("save with unknown output");
    assert_eq!(count, 2);
    assert_mod_entries(
        &fallback_target,
        &[("1500000009", "999999"), ("1500000002", "Object")],
    );

    // Empty output control value -> empty chain text, not an omitted entry.
    let empty_output_target = temp.path().join("out").join("texts_empty_output.xml");
    let input = SaveLanguageInput::new("", "Object", "1500000009", "", "1500000002", "");
    dictionary
        .save_language_file(&empty_output_target, &input)
        .unwrap();
    assert_mod_entries(
        &empty_output_target,
        &[("1500000009", ""), ("1500000002", "Object")],
    );
}

#[test]
fn add_and_remove_gui_text_helpers() {
    let temp = scratch_dir();

    // Below the base GUID threshold: nothing is created.
    let low_root = temp.path().join("low_mod");
    let report = add_gui_text(&low_root, "1399999999", "Ignored").unwrap();
    assert!(report.skipped_below_threshold);
    assert!(report.written_files.is_empty());
    assert!(!mod_gui_dir(&low_root).exists());
    let report = add_gui_text(&low_root, "not-a-guid", "Ignored").unwrap();
    assert!(report.skipped_below_threshold);

    // Fresh mod: all eleven files are created with declaration + entry.
    let root = temp.path().join("mod");
    let report = add_gui_text(&root, "1400000101", "First & <text>").unwrap();
    assert!(!report.skipped_below_threshold);
    assert_eq!(report.replaced_entries, 0);
    assert_eq!(report.written_files.len(), 11);
    for language in Language::ALL {
        let path = mod_gui_dir(&root).join(language.text_file_name());
        assert!(path.is_file());
        let raw = read_file(&path);
        assert!(raw.starts_with("<?xml version=\"1.0\"?>"));
        assert_mod_entries(&path, &[("1400000101", "First & <text>")]);
    }

    // Same GUID again replaces the entry in every file, never duplicates it.
    let report = add_gui_text(&root, "1400000101", "Second").unwrap();
    assert_eq!(report.replaced_entries, 11);
    assert_eq!(report.written_files.len(), 11);
    for language in Language::ALL {
        assert_mod_entries(
            &mod_gui_dir(&root).join(language.text_file_name()),
            &[("1400000101", "Second")],
        );
    }

    // A second GUID appends after the first.
    add_gui_text(&root, "1400000102", "Another").unwrap();
    for language in Language::ALL {
        assert_mod_entries(
            &mod_gui_dir(&root).join(language.text_file_name()),
            &[("1400000101", "Second"), ("1400000102", "Another")],
        );
    }

    // Existing author-style file: unknown content/comment/formatting survive;
    // missing files are created; a missing ModOp is created; all ModOps receive
    // the entry; matching GUIDs are replaced.
    let mixed = temp.path().join("mixed_mod");
    let gui_dir = mod_gui_dir(&mixed);
    write_file(
        &gui_dir.join("texts_english.xml"),
        r#"<ModOps>
  <ModOp Path="/TextExport/Texts" Type="add">
    <!-- keep this comment -->
    <Text>
      <GUID>2000006000</GUID>
      <Text>Advanced Chocolate Factory</Text>
    </Text>
    <Extra><value>keep</value></Extra>
    <Text>
      <GUID>1400000200</GUID>
      <Text>Old value</Text>
    </Text>
  </ModOp>
  <ModOp Path="/TextExport/Texts" Type="add">
    <Text>
      <GUID>1400000200</GUID>
      <Text>Old duplicate</Text>
    </Text>
  </ModOp>
</ModOps>
"#,
    );
    write_file(&gui_dir.join("texts_german.xml"), "<ModOps/>");
    let report = add_gui_text(&mixed, "1400000200", "New value").unwrap();
    assert_eq!(report.replaced_entries, 2);
    assert_eq!(report.written_files.len(), 11);
    let english = read_file(&gui_dir.join("texts_english.xml"));
    assert!(english.contains("<!-- keep this comment -->"));
    assert!(english.contains("<Extra><value>keep</value></Extra>"));
    let english_entries = mod_text_entries(&gui_dir.join("texts_english.xml"));
    assert_eq!(
        english_entries
            .iter()
            .filter(|entry| entry.0 == "1400000200")
            .count(),
        2,
        "both ModOps receive the replacement entry"
    );
    assert!(
        english_entries
            .iter()
            .all(|entry| entry.0 != "1400000200" || entry.1 == "New value")
    );
    assert!(english_entries.contains(&(
        "2000006000".to_owned(),
        "Advanced Chocolate Factory".to_owned()
    )));
    let german_entries = mod_text_entries(&gui_dir.join("texts_german.xml"));
    assert_eq!(
        german_entries,
        vec![("1400000200".to_owned(), "New value".to_owned())]
    );
    let german_raw = read_file(&gui_dir.join("texts_german.xml"));
    assert!(german_raw.contains("<ModOp Type=\"add\" Path=\"/TextExport/Texts\">"));

    // A wrong root aborts before any file is written.
    let bad = temp.path().join("bad_mod");
    write_file(&mod_gui_dir(&bad).join("texts_english.xml"), "<NotModOps/>");
    let report = add_gui_text(&bad, "1400000300", "Text");
    assert!(matches!(
        report,
        Err(TranslationError::UnexpectedRoot { .. })
    ));
    assert!(!mod_gui_dir(&bad).join("texts_german.xml").exists());
    assert_eq!(
        read_file(&mod_gui_dir(&bad).join("texts_english.xml")),
        "<NotModOps/>"
    );

    // REMOVEGUITEXT: remove from every existing file and every ModOp.
    let removal_root = temp.path().join("removal_mod");
    add_gui_text(&removal_root, "1400000400", "Remove me").unwrap();
    add_gui_text(&removal_root, "1400000401", "Keep me").unwrap();
    let report = remove_gui_text(&removal_root, "1400000400").unwrap();
    assert_eq!(report.removed_entries, 11);
    assert_eq!(report.changed_files.len(), 11);
    assert!(report.missing_files.is_empty());
    for language in Language::ALL {
        assert_mod_entries(
            &mod_gui_dir(&removal_root).join(language.text_file_name()),
            &[("1400000401", "Keep me")],
        );
    }
    let unchanged_path = mod_gui_dir(&removal_root).join("texts_english.xml");
    let before = fs::read(&unchanged_path).unwrap();
    let report = remove_gui_text(&removal_root, "1400000999").unwrap();
    assert_eq!(report.removed_entries, 0);
    assert!(report.changed_files.is_empty());
    assert_eq!(fs::read(&unchanged_path).unwrap(), before);

    // Missing language files are reported, not errors.
    fs::remove_file(mod_gui_dir(&removal_root).join("texts_german.xml")).unwrap();
    let report = remove_gui_text(&removal_root, "1400000401").unwrap();
    assert_eq!(report.removed_entries, 10);
    assert_eq!(report.changed_files.len(), 10);
    assert_eq!(
        report.missing_files,
        vec![mod_gui_dir(&removal_root).join("texts_german.xml")]
    );
    for language in Language::ALL {
        let path = mod_gui_dir(&removal_root).join(language.text_file_name());
        if path.exists() {
            assert!(mod_text_entries(&path).is_empty());
            let raw = read_file(&path);
            assert!(raw.contains("</ModOp>"));
            assert!(raw.contains("</ModOps>"));
        }
    }

    // Remove across two ModOps in an existing file.
    let multi = temp.path().join("multi_mod");
    write_file(
        &mod_gui_dir(&multi).join("texts_english.xml"),
        r#"<ModOps>
  <ModOp Type="add" Path="/TextExport/Texts">
    <Text><GUID>1400000500</GUID><Text>One</Text></Text>
    <Text><GUID>1400000999</GUID><Text>Keep</Text></Text>
  </ModOp>
  <ModOp Type="add" Path="/TextExport/Texts">
    <Text><GUID>1400000500</GUID><Text>Two</Text></Text>
  </ModOp>
</ModOps>
"#,
    );
    let report = remove_gui_text(&multi, "1400000500").unwrap();
    assert_eq!(report.removed_entries, 2);
    assert_eq!(report.changed_files.len(), 1);
    assert_eq!(report.missing_files.len(), 10);
    assert_mod_entries(
        &mod_gui_dir(&multi).join("texts_english.xml"),
        &[("1400000999", "Keep")],
    );
}

#[test]
fn save_text_to_language_files_skips_missing_and_replaces_duplicates() {
    let temp = scratch_dir();
    let gui_dir = temp
        .path()
        .join("mod")
        .join("data")
        .join("config")
        .join("gui");
    let author = r#"<ModOps>
  <ModOp Type="add" Path="/TextExport/Texts">
    <Text>
      <GUID>1400000600</GUID>
      <Text>Existing</Text>
    </Text>
  </ModOp>
</ModOps>
"#;
    write_file(&gui_dir.join("texts_english.xml"), author);
    write_file(&gui_dir.join("texts_german.xml"), author);

    let report = save_text_to_language_files(&gui_dir, "1400000700", "Field & <text>")
        .expect("append field text");
    assert_eq!(
        report.updated_files,
        vec![
            gui_dir.join("texts_english.xml"),
            gui_dir.join("texts_german.xml")
        ]
    );
    assert_eq!(report.missing_files.len(), 9);
    for path in &report.updated_files {
        assert_mod_entries(
            path,
            &[("1400000600", "Existing"), ("1400000700", "Field & <text>")],
        );
    }

    // Calling again replaces the same GUID rather than duplicating it; missing
    // files are still skipped and reported (the original looped forever).
    let report = save_text_to_language_files(&gui_dir, "1400000700", "Field updated")
        .expect("replace field text");
    assert_eq!(report.updated_files.len(), 2);
    assert_eq!(report.missing_files.len(), 9);
    for path in &report.updated_files {
        assert_mod_entries(
            path,
            &[("1400000600", "Existing"), ("1400000700", "Field updated")],
        );
    }
    assert_eq!(
        read_file(&gui_dir.join("texts_english.xml"))
            .matches("1400000700")
            .count(),
        1
    );

    // No existing language files: all missing, no error and no directory created.
    let none_dir = temp
        .path()
        .join("no_files")
        .join("data")
        .join("config")
        .join("gui");
    let report = save_text_to_language_files(&none_dir, "1400000700", "Nowhere").unwrap();
    assert!(report.updated_files.is_empty());
    assert_eq!(report.missing_files.len(), 11);
    assert!(!none_dir.exists());

    // A wrong root aborts before any file is modified.
    let bad_dir = temp
        .path()
        .join("bad")
        .join("data")
        .join("config")
        .join("gui");
    write_file(&bad_dir.join("texts_english.xml"), "<Nope/>");
    write_file(&bad_dir.join("texts_german.xml"), author);
    assert!(matches!(
        save_text_to_language_files(&bad_dir, "1400000700", "Text"),
        Err(TranslationError::UnexpectedRoot { .. })
    ));
    assert_eq!(read_file(&bad_dir.join("texts_german.xml")), author);
}

#[test]
fn update_text_replaces_everywhere_and_requires_known_guid() {
    let temp = scratch_dir();
    let mut dictionary = GameTextDictionary::new();
    dictionary.add_text("1400000800", "New & <name>");

    // Two ModOps plus a stray Text node: UPDATETEXT's //Text[GUID='...'] query
    // removes every old occurrence and appends to every ModOp.
    let file = temp
        .path()
        .join("mods")
        .join("[Sessions] ModTool")
        .join("data")
        .join("config")
        .join("gui")
        .join("texts_german.xml");
    write_file(
        &file,
        r#"<ModOps>
  <ModOp Type="add" Path="/TextExport/Texts">
    <!-- keep -->
    <Text>
      <GUID>1400000800</GUID>
      <Text>Old one</Text>
    </Text>
    <Text>
      <GUID>1400000801</GUID>
      <Text>Keep</Text>
    </Text>
  </ModOp>
  <ModOp Type="add" Path="/TextExport/Texts">
    <Text><GUID>1400000800</GUID><Text>Old two</Text></Text>
  </ModOp>
</ModOps>
"#,
    );
    let outcome = dictionary
        .update_text_in_file(&file, "1400000800")
        .expect("update text");
    assert_eq!(
        outcome,
        UpdateTextOutcome::Updated {
            entries_written: 2,
            removed_entries: 2,
        }
    );
    assert_mod_entries(
        &file,
        &[
            ("1400000801", "Keep"),
            ("1400000800", "New & <name>"),
            ("1400000800", "New & <name>"),
        ],
    );
    let raw = read_file(&file);
    assert!(raw.contains("<!-- keep -->"));
    assert!(raw.contains("New &amp; &lt;name&gt;"));

    // Missing GUID in the dictionary is a structured error, not a null item.
    let bytes_before = fs::read(&file).unwrap();
    assert!(matches!(
        dictionary.update_text_in_file(&file, "1400000999"),
        Err(TranslationError::MissingDictionaryEntry(_))
    ));
    assert_eq!(fs::read(&file).unwrap(), bytes_before);

    // Missing file is a no-op report (the original silently ignored it).
    let missing = temp.path().join("missing_texts.xml");
    assert_eq!(
        dictionary
            .update_text_in_file(&missing, "1400000800")
            .unwrap(),
        UpdateTextOutcome::FileMissing
    );
    assert!(!missing.exists());
    // A missing file is reported before consulting the dictionary, matching
    // the original _XMLFILEOPEN guard; an unknown GUID on an existing file is
    // the structured dictionary error checked above.
    assert_eq!(
        dictionary
            .update_text_in_file(&missing, "1400000999")
            .unwrap(),
        UpdateTextOutcome::FileMissing
    );

    // <ModOps> without a ModOp gets one created (the original silently failed).
    let no_modop = temp.path().join("no_modop.xml");
    write_file(&no_modop, "<ModOps>\n</ModOps>\n");
    let outcome = dictionary
        .update_text_in_file(&no_modop, "1400000800")
        .unwrap();
    assert_eq!(
        outcome,
        UpdateTextOutcome::Updated {
            entries_written: 1,
            removed_entries: 0,
        }
    );
    let raw = read_file(&no_modop);
    assert!(raw.contains("<ModOp Type=\"add\" Path=\"/TextExport/Texts\">"));
    assert_mod_entries(&no_modop, &[("1400000800", "New & <name>")]);

    // A root that is neither ModOps nor contains ModOp is an error.
    let wrong = temp.path().join("wrong_update.xml");
    write_file(&wrong, "<Other/>");
    assert!(matches!(
        dictionary.update_text_in_file(&wrong, "1400000800"),
        Err(TranslationError::UnexpectedRoot { .. })
    ));
    assert_eq!(read_file(&wrong), "<Other/>");

    // Language-file wrapper and explicit language selection.
    let mut language_dict = GameTextDictionary::new();
    language_dict.add_text("1400000800", "English name");
    let gui_dir = temp
        .path()
        .join("mod")
        .join("data")
        .join("config")
        .join("gui");
    write_file(
        &gui_dir.join("texts_english.xml"),
        "<ModOps><ModOp Type=\"add\" Path=\"/TextExport/Texts\"><Text><GUID>1400000800</GUID><Text>Old</Text></Text></ModOp></ModOps>",
    );
    let outcome = language_dict
        .update_text_in_language_file(&gui_dir, &game_language("english"), "1400000800")
        .unwrap();
    assert_eq!(
        outcome,
        UpdateTextOutcome::Updated {
            entries_written: 1,
            removed_entries: 1,
        }
    );
    assert_mod_entries(
        &gui_dir.join("texts_english.xml"),
        &[("1400000800", "English name")],
    );
    assert_eq!(
        language_dict
            .update_text_in_language_file(&gui_dir, &game_language("german"), "1400000800")
            .unwrap(),
        UpdateTextOutcome::FileMissing
    );
    assert!(!gui_dir.join("texts_german.xml").exists());
}

#[test]
fn update_text_all_languages_and_game_mod_paths() {
    let temp = scratch_dir();
    let game_root = temp.path().join("Anno 1800");
    let gui_dir = game_root
        .join("mods")
        .join("[Sessions] ModTool")
        .join("data")
        .join("config")
        .join("gui");
    let session_file = r#"<ModOps>
  <ModOp Type="add" Path="/TextExport/Texts">
    <!-- keep -->
    <Text>
      <GUID>1400000600</GUID>
      <Text>Old name</Text>
    </Text>
    <Text>
      <GUID>1400000700</GUID>
      <Text>Other</Text>
    </Text>
  </ModOp>
</ModOps>
"#;
    for language in ["german", "english", "brazilian", "portuguese"] {
        write_file(&gui_dir.join(format!("texts_{language}.xml")), session_file);
    }
    let mut dictionary = GameTextDictionary::new();
    dictionary.add_text("1400000600", "Session One");
    dictionary.add_text("1400000700", "Other text");

    let report = dictionary
        .update_text_in_mod_all_languages(&game_root, "[Sessions] ModTool", "1400000600")
        .expect("update all session language files");
    assert_eq!(report.entries_written, 4);
    assert_eq!(report.updated_files.len(), 4);
    for language in ["german", "english", "brazilian", "portuguese"] {
        let path = gui_dir.join(format!("texts_{language}.xml"));
        assert!(report.updated_files.contains(&path));
        assert_mod_entries(
            &path,
            &[("1400000700", "Other"), ("1400000600", "Session One")],
        );
        assert!(read_file(&path).contains("<!-- keep -->"));
    }

    // Explicit single-language update (the original hard-coded German).
    dictionary.add_text("1400000600", "Session One EN");
    let outcome = dictionary
        .update_text_in_mod_language_file(
            &game_root,
            "[Sessions] ModTool",
            &game_language("english"),
            "1400000600",
        )
        .expect("update English session text");
    assert_eq!(
        outcome,
        UpdateTextOutcome::Updated {
            entries_written: 1,
            removed_entries: 1,
        }
    );
    assert_mod_entries(
        &gui_dir.join("texts_english.xml"),
        &[("1400000700", "Other"), ("1400000600", "Session One EN")],
    );
    assert_mod_entries(
        &gui_dir.join("texts_german.xml"),
        &[("1400000700", "Other"), ("1400000600", "Session One")],
    );

    // Missing dictionary entry, missing language file and unsafe mod paths.
    assert!(matches!(
        dictionary.update_text_in_mod_all_languages(&game_root, "[Sessions] ModTool", "1400000999"),
        Err(TranslationError::MissingDictionaryEntry(_))
    ));
    assert_eq!(
        dictionary
            .update_text_in_mod_language_file(
                &game_root,
                "[Sessions] ModTool",
                &game_language("klingon"),
                "1400000600",
            )
            .unwrap(),
        UpdateTextOutcome::FileMissing
    );
    assert!(!gui_dir.join("texts_klingon.xml").exists());
    for unsafe_folder in ["../evil", "..\\evil", "a/../../evil", "C:\\temp"] {
        assert!(
            matches!(
                dictionary.update_text_in_mod_all_languages(
                    &game_root,
                    unsafe_folder,
                    "1400000600"
                ),
                Err(TranslationError::UnsafeModPath { .. })
            ),
            "should reject unsafe mod folder {unsafe_folder:?}"
        );
    }
    assert!(!game_root.join("evil").exists());

    // No texts_*.xml files: a no-op empty report, even without a dictionary
    // entry (nothing would be written).
    let empty_gui_dir = temp.path().join("empty_game_mod_gui");
    fs::create_dir_all(&empty_gui_dir).unwrap();
    let mut empty_dict = GameTextDictionary::new();
    let report = empty_dict
        .update_text_in_all_language_files(&empty_gui_dir, "1400000999")
        .unwrap();
    assert!(report.updated_files.is_empty());
    assert_eq!(report.entries_written, 0);

    // All-language update pre-validates files: one malformed file aborts before
    // any file is rewritten.
    let second_root = temp.path().join("second_game");
    let second_gui = second_root
        .join("mods")
        .join("Mod")
        .join("data")
        .join("config")
        .join("gui");
    let good = "<ModOps>\n  <ModOp Type=\"add\" Path=\"/TextExport/Texts\">\n    <Text><GUID>1400000900</GUID><Text>Old</Text></Text>\n  </ModOp>\n</ModOps>\n";
    write_file(&second_gui.join("texts_english.xml"), good);
    write_file(&second_gui.join("texts_german.xml"), "<Other/>");
    let mut second_dict = GameTextDictionary::new();
    second_dict.add_text("1400000900", "New");
    let before = fs::read(second_gui.join("texts_english.xml")).unwrap();
    assert!(matches!(
        second_dict.update_text_in_mod_all_languages(&second_root, "Mod", "1400000900"),
        Err(TranslationError::UnexpectedRoot { .. })
    ));
    assert_eq!(
        fs::read(second_gui.join("texts_english.xml")).unwrap(),
        before
    );
}

// ---------------------------------------------------------------------------
// Real shipped data (skipped cleanly when unavailable)
// ---------------------------------------------------------------------------

#[test]
fn real_gui_translations_and_mod_language_files() {
    let root = workspace_root();
    let real_trans = root
        .join("ModTool_5.5")
        .join("ModTool")
        .join("local")
        .join("trans_ger.xml");
    let real_seed = root
        .join("ModTool_5.5")
        .join("ModTool")
        .join("res")
        .join("trans_ger.xml");
    if real_trans.is_file() {
        let dictionary = GuiTranslations::load(&real_trans).expect("load real trans_ger.xml");
        // 1,376 Items but 1,248 distinct case-sensitive GUI keys (Scripting.
        // Dictionary keys are case-sensitive: "All", "all" and "ALLE" differ).
        // The real file contains duplicates with different non-empty
        // translations (e.g. "All" -> "Alle"/"ALLE"); the first non-empty one
        // wins as before.
        assert_eq!(dictionary.len(), 1248);
        assert_eq!(dictionary.translate("Close"), "Schließen");
        assert_eq!(dictionary.translate("Home"), "Startseite");
        assert_eq!(dictionary.translate(" in menu "), " im Menü ");
        assert_eq!(
            dictionary.translate("Hold CTRL and click to create selected route"),
            "Mit Strg-Klick die gewählte Route erstellen"
        );
        assert_eq!(dictionary.translate("All"), "Alle");
        assert_eq!(dictionary.translate("all"), "Alle");
        // The second "All" entry's "ALLE" is not reachable by its own key.
        assert_eq!(dictionary.translate("ALLE"), "ALLE");
        assert_eq!(dictionary.translate("AdditionalSupply"), "Zus. Bewohner");
        // The original AutoIt mapped this duplicate key to the empty first
        // <trans/> and displayed a blank label; the fix picks the real value.
        assert_eq!(
            dictionary.translate("GUID is in use by"),
            "GUID in Benutzung von"
        );
        assert_eq!(dictionary.gt("<<Close>>"), "Close");
        let rows = dictionary.translation_rows();
        assert_eq!(rows.len(), 1376);
        assert!(rows.contains(&("GUID is in use by".to_owned(), String::new())));
        assert!(rows.contains(&(
            "GUID is in use by".to_owned(),
            "GUID in Benutzung von".to_owned()
        )));
        assert!(rows.contains(&("All".to_owned(), "Alle".to_owned())));
        assert!(rows.contains(&("All".to_owned(), "ALLE".to_owned())));
        // The literal \n in this real entry is expanded to CRLF.
        let multiline = dictionary
            .translate("Manual settings are NOT recommended!\\nUse [Choose boosters] instead.");
        assert!(multiline.starts_with("Manuelle Erstellung wird nicht empfohlen!\r\n"));
        assert!(!multiline.contains("\\n"));
    } else {
        eprintln!(
            "skipping real GUI translation test: {} not present",
            real_trans.display()
        );
    }

    if real_seed.is_file() {
        let temp = scratch_dir();
        let target = temp.path().join("trans_eng.xml");
        let report =
            create_language_xml(&target, &real_seed).expect("seed from real trans_ger.xml");
        assert!(report.created);
        assert_eq!(report.seed_gui_entries, 1248);
        assert_eq!(report.added, 1248);
        let seeded = GuiTranslations::load(&target).expect("load seeded real dictionary");
        assert_eq!(seeded.len(), 1248);
        assert_eq!(seeded.translate("Close"), "Close");
        assert_eq!(seeded.translate("GUID is in use by"), "GUID is in use by");
    } else {
        eprintln!(
            "skipping real seed test: {} not present",
            real_seed.display()
        );
    }

    // Real mod language files shipped in EditorFiles (ModOps/ModOp/Text).
    let real_mod_german = root
        .join("ModTool_5.5")
        .join("ModTool")
        .join("EditorFiles")
        .join("ResearchFeature")
        .join("data")
        .join("config")
        .join("gui")
        .join("texts_german.xml");
    if real_mod_german.is_file() {
        let mut dictionary = GameTextDictionary::new();
        let report = dictionary
            .read_mod_lang_text_file(&real_mod_german)
            .expect("read real mod language file");
        assert!(report.loaded);
        assert!(report.entries_updated >= 4);
        assert!(report.used_guids.contains(&"2000006000".to_owned()));
        assert_eq!(
            dictionary.text_for_id("2000006000"),
            "Fortschrittliche Schokoladenfabrik"
        );
    } else {
        eprintln!(
            "skipping real mod language test: {} not present",
            real_mod_german.display()
        );
    }

    let real_mod_english = root
        .join("ModTool_5.5")
        .join("ModTool")
        .join("EditorFiles")
        .join("TradeContractFeature")
        .join("data")
        .join("config")
        .join("gui")
        .join("texts_english.xml");
    if real_mod_english.is_file() {
        let mut dictionary = GameTextDictionary::new();
        let report = dictionary
            .read_mod_lang_text_file(&real_mod_english)
            .expect("read real TradeContractFeature texts");
        assert!(report.loaded);
        assert_eq!(
            dictionary.text_for_id("1610000000"),
            "Pogobuckel's General Store"
        );
        assert_eq!(
            dictionary.text_for_id("1610000001"),
            "Come in and find out..."
        );
    } else {
        eprintln!(
            "skipping real TradeContractFeature test: {} not present",
            real_mod_english.display()
        );
    }
}

#[test]
fn real_retail_game_texts_clean_br_and_zero_width_spaces() {
    let root = workspace_root();
    let gui_dir = root
        .join("target")
        .join("retail-live")
        .join("data")
        .join("config")
        .join("gui");
    let english = gui_dir.join("texts_english.xml");
    let german = gui_dir.join("texts_german.xml");
    if !english.is_file() {
        eprintln!(
            "skipping real retail game text test: {} not present",
            english.display()
        );
        return;
    }
    let english_dictionary =
        GameTextDictionary::from_game_texts_xml(&english).expect("load retail texts_english.xml");
    assert_eq!(english_dictionary.original_len(), 58_682);
    assert_eq!(
        english_dictionary.text_for_id("1010052"),
        "Farmer Workforce"
    );
    // GUID 10000003 contains &lt;br /&gt; in the retail file. The original C#
    // cleanup only removed "<br/>"/"<br>", leaving "<br />" behind.
    let cleaned_br = english_dictionary.text_for_id("10000003");
    assert_eq!(
        cleaned_br,
        "Press [GamepadActionManager GamepadActionTooltip(CameraNavigateToKontorOrNextOfSelection)] to jump back to your trading post(Deselect any building or ship first)"
    );
    assert!(!cleaned_br.contains("<br"));
    assert!(!english_dictionary.text_for_id("24921").contains("<br"));
    // Game text entities are decoded once ("Goods &amp; Production Buildings"
    // in the XML becomes "Goods & Production Buildings").
    assert_eq!(
        english_dictionary.text_for_id("302"),
        "Goods & Production Buildings"
    );
    assert_eq!(
        english_dictionary.text_for_id("311"),
        "Special Buildings & Effects"
    );

    if german.is_file() {
        let german_dictionary =
            GameTextDictionary::from_game_texts_xml(&german).expect("load retail texts_german.xml");
        assert_eq!(german_dictionary.original_len(), 58_648);
        // The real German value contains a zero-width space: "Bauern-\u{200B}Arbeitskaft".
        assert_eq!(
            german_dictionary.text_for_id("1010052"),
            "Bauern-Arbeitskaft"
        );
    } else {
        eprintln!(
            "skipping German zero-width check: {} not present",
            german.display()
        );
    }
}

#[test]
fn refresh_texts_loads_mod_language_files_en_de_and_skips_disabled_or_missing() {
    let temp = scratch_dir();
    let root = temp.path();
    // _mod_a: English + German language files.
    write_file(
        &mod_gui_dir(&root.join("_mod_a")).join("texts_english.xml"),
        "<TextExport><Texts>\
         <Text><GUID>500</GUID><Text>Hello</Text></Text>\
         <Text><GUID>1400000001</GUID><Text>Mod Name</Text></Text>\
         </Texts></TextExport>",
    );
    write_file(
        &mod_gui_dir(&root.join("_mod_a")).join("texts_german.xml"),
        "<TextExport><Texts>\
         <Text><GUID>500</GUID><Text>Hallo</Text></Text>\
         <Text><GUID>1400000001</GUID><Text>Mod Name DE</Text></Text>\
         </Texts></TextExport>",
    );
    // _mod_b: English only; later folder overrides GUID 500.
    write_file(
        &mod_gui_dir(&root.join("_mod_b")).join("texts_english.xml"),
        "<TextExport><Texts>\
         <Text><GUID>500</GUID><Text>Hello override</Text></Text>\
         <Text><GUID>600</GUID><Text>Only EN</Text></Text>\
         </Texts></TextExport>",
    );
    // _mod_empty: has assets but no language file.
    write_file(
        &root.join("_mod_empty/data/config/export/main/asset/assets.xml"),
        "<ModOps/>",
    );
    // Disabled/hidden mods and a plain file are skipped by DOREFRESH.
    write_file(
        &mod_gui_dir(&root.join("-disabled")).join("texts_english.xml"),
        "<TextExport><Texts><Text><GUID>700</GUID><Text>Disabled</Text></Text></Texts></TextExport>",
    );
    write_file(
        &mod_gui_dir(&root.join(".hidden")).join("texts_english.xml"),
        "<TextExport><Texts><Text><GUID>701</GUID><Text>Hidden</Text></Text></Texts></TextExport>",
    );
    write_file(&root.join("notes.txt"), "not a folder");

    let mut dictionary = GameTextDictionary::new();
    dictionary.add_text("500", "Original");
    let report = refresh_texts(&mut dictionary, root, &game_language("english"), false);
    assert_eq!(report.folders_scanned, 3, "{report:?}");
    assert_eq!(report.files_loaded, 2, "{report:?}");
    assert_eq!(report.missing_files, 1, "{report:?}");
    assert!(report.errors.is_empty(), "{report:?}");
    assert_eq!(report.entries_updated, 4);
    // GUID 500 existed initially and was replaced by _mod_a and _mod_b.
    assert_eq!(report.replaced_existing, 2);
    assert_eq!(report.used_guids, ["1400000001"]);
    assert_eq!(dictionary.text_for_id("500"), "Hello override");
    assert_eq!(dictionary.text_for_id("1400000001"), "Mod Name");
    assert_eq!(dictionary.text_for_id("600"), "Only EN");
    // Disabled/hidden folders were skipped (GUIDs stay unknown).
    assert_eq!(dictionary.text_for_id("700"), "700");
    assert_eq!(dictionary.text_for_id("701"), "701");

    // German: only _mod_a has texts_german.xml; a missing language file
    // leaves the dictionary untouched (READMODLANGTEXT returned 0).
    let mut german = GameTextDictionary::new();
    let report = refresh_texts(&mut german, root, &game_language("german"), false);
    assert_eq!(report.folders_scanned, 3, "{report:?}");
    assert_eq!(report.files_loaded, 1, "{report:?}");
    assert_eq!(report.missing_files, 2, "{report:?}");
    assert_eq!(report.entries_updated, 2);
    assert_eq!(german.text_for_id("500"), "Hallo");
    assert_eq!(german.text_for_id("1400000001"), "Mod Name DE");
    assert_eq!(german.text_for_id("600"), "600");

    // $DIRECT = 1: the folder argument is itself a mod folder.
    let mut direct = GameTextDictionary::new();
    let report = refresh_texts(
        &mut direct,
        &root.join("_mod_a"),
        &game_language("english"),
        true,
    );
    assert_eq!(report.folders_scanned, 1, "{report:?}");
    assert_eq!(report.files_loaded, 1, "{report:?}");
    assert_eq!(report.missing_files, 0);
    assert_eq!(report.entries_updated, 2);
    assert_eq!(direct.text_for_id("500"), "Hello");
    let before = direct.len();
    let report = refresh_texts(
        &mut direct,
        &root.join("_mod_b"),
        &game_language("german"),
        true,
    );
    assert_eq!(report.folders_scanned, 1);
    assert_eq!(report.files_loaded, 0);
    assert_eq!(report.missing_files, 1);
    assert_eq!(
        direct.len(),
        before,
        "dictionary unchanged for missing file"
    );
    // DOREFRESH skips an entry whose string starts with '-' or '.'.
    let mut skipped = GameTextDictionary::new();
    let report = refresh_texts(
        &mut skipped,
        Path::new("-disabled"),
        &game_language("english"),
        true,
    );
    assert_eq!(report.folders_scanned, 0);
    assert!(report.errors.is_empty());

    // Unreadable/malformed language file: reported in errors, remaining
    // folders still load. A DTD declaration is refused by the tolerant parser.
    write_file(
        &mod_gui_dir(&root.join("_mod_bad")).join("texts_english.xml"),
        "<!DOCTYPE TextExport [<!ENTITY x \"y\">]><TextExport/>",
    );
    let mut with_error = GameTextDictionary::new();
    let report = refresh_texts(&mut with_error, root, &game_language("english"), false);
    assert_eq!(report.folders_scanned, 4, "{report:?}");
    assert_eq!(report.files_loaded, 2, "{report:?}");
    assert_eq!(report.missing_files, 1, "{report:?}");
    assert_eq!(report.errors.len(), 1, "{report:?}");
    assert_eq!(
        report.errors[0].0,
        mod_gui_dir(&root.join("_mod_bad")).join("texts_english.xml")
    );
    assert_eq!(with_error.text_for_id("500"), "Hello override");
    assert_eq!(with_error.text_for_id("600"), "Only EN");

    // Missing root folder: empty report (no DOREFRESH call in the source).
    let mut none = GameTextDictionary::new();
    let report = refresh_texts(
        &mut none,
        &root.join("does-not-exist"),
        &game_language("english"),
        false,
    );
    assert_eq!(report, RefreshTextsReport::default());
    assert!(none.is_empty());
}

/// `texts_english.xml` of a mod that ModTool 5.5 itself saved.
#[test]
fn language_files_are_byte_equal_to_the_original() {
    let saved = "<ModOps>\r\n  <ModOp Type=\"add\" Path=\"/TextExport/Texts\">\r\n    <Text>\r\n      \
                 <GUID>1400000000</GUID>\r\n      <Text>Beweis Getreide</Text>\r\n    </Text>\r\n  \
                 </ModOp>\r\n</ModOps>";
    assert_eq!(
        modtool_features::translation::language_file_xml([("1400000000", "Beweis Getreide")]),
        saved
    );
    // A description of several lines keeps no carriage return.
    let text = modtool_features::translation::language_file_xml([("1400000000", "a\r\nb")]);
    assert!(text.contains("<Text>a\nb</Text>"));
}

/// 44131: codes 58-64 stay, so a semicolon is kept.
#[test]
fn clean_string_is_the_same_everywhere() {
    use modtool_features::{buildmenu, editors, editors_objects};
    for (name, clean) in [("A;B c", "a;b_c"), ("Ä?ß.é", "aess_e")] {
        assert_eq!(buildmenu::clean_string(name), clean);
        assert_eq!(editors::clean_string(name, 1), clean);
        assert_eq!(editors_objects::clean_string(name, 1), clean);
    }
}
