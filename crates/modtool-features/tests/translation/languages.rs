use super::*;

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
fn a_mod_gets_one_text_file_for_each_language_the_game_can_show() {
    // `$G_LANGUAGE_TEXTFILES` (38954) holds these eleven names, and the game's
    // own language table has the same eleven entries. The game also ships
    // text files for Brazilian and Portuguese, but it cannot choose them.
    let expected: Vec<&str> = Language::ALL
        .iter()
        .map(|language| language.text_file_name())
        .collect();
    assert_eq!(GAME_TEXT_FILES.to_vec(), expected);
    assert_eq!(GAME_TEXT_FILES.len(), 11);
    for file in GAME_TEXT_FILES {
        assert!(
            !file.contains("brazilian") && !file.contains("portuguese"),
            "{file}"
        );
    }
}

#[test]
fn refresh_texts_visits_mod_folders_in_windows_order() {
    let temp = scratch_dir();
    let root = temp.path().join("mods");
    let names = ["m-m", "m1", "ma", "mB1", "mb10", "mb9", "mk", "m_u"];
    for name in names {
        let gui = root.join(name).join("data/config/gui");
        fs::create_dir_all(gui.join("texts_english.xml")).unwrap();
    }
    let mut dictionary = GameTextDictionary::new();
    let report = refresh_texts(&mut dictionary, &root, &game_language("english"), false);
    let visited: Vec<String> = report
        .errors
        .iter()
        .map(|(path, _)| {
            path.strip_prefix(&root)
                .unwrap()
                .components()
                .next()
                .unwrap()
                .as_os_str()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    assert_eq!(visited, names);
}
