use super::*;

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
    assert!(final_raw.contains("<Extra id=\"keep\">\r\n    <foo>bar</foo>\r\n  </Extra>"));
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
