use super::*;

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
    let expected_names: Vec<PathBuf> = GAME_TEXT_FILES
        .into_iter()
        .map(|file| gui_dir.join(file))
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
    // No file for a language the game cannot show.
    assert!(!gui_dir.join("texts_brazilian.xml").exists());
    assert!(!gui_dir.join("texts_portuguese.xml").exists());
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
    for file in GAME_TEXT_FILES {
        assert_eq!(read_file(&gui_dir.join(file)), empty_expected);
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

    // Fresh mod: all files are created with declaration + entry.
    let root = temp.path().join("mod");
    let report = add_gui_text(&root, "1400000101", "First & <text>").unwrap();
    assert!(!report.skipped_below_threshold);
    assert_eq!(report.replaced_entries, 0);
    assert_eq!(report.written_files.len(), 11);
    for file in GAME_TEXT_FILES {
        let path = mod_gui_dir(&root).join(file);
        assert!(path.is_file());
        let raw = read_file(&path);
        assert!(raw.starts_with("<?xml version=\"1.0\"?>"));
        assert_mod_entries(&path, &[("1400000101", "First & <text>")]);
    }

    // Same GUID again replaces the entry in every file, never duplicates it.
    let report = add_gui_text(&root, "1400000101", "Second").unwrap();
    assert_eq!(report.replaced_entries, 11);
    assert_eq!(report.written_files.len(), 11);
    for file in GAME_TEXT_FILES {
        assert_mod_entries(&mod_gui_dir(&root).join(file), &[("1400000101", "Second")]);
    }

    // A second GUID appends after the first.
    add_gui_text(&root, "1400000102", "Another").unwrap();
    for file in GAME_TEXT_FILES {
        assert_mod_entries(
            &mod_gui_dir(&root).join(file),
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
    for file in GAME_TEXT_FILES {
        assert_mod_entries(
            &mod_gui_dir(&removal_root).join(file),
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
    for file in GAME_TEXT_FILES {
        let path = mod_gui_dir(&removal_root).join(file);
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

#[test]
fn text_files_the_game_cannot_show_are_kept_in_step_where_they_exist() {
    // A session mod of the original, and a mod of an earlier build, hold
    // `texts_brazilian.xml` and `texts_portuguese.xml`. A new mod gets none.
    // An existing one is changed together with the others: the GUID checks
    // read every text file, so a stale one would keep a removed GUID "in use".
    let temp = scratch_dir();
    let root = temp.path().join("old_mod");
    add_gui_text(&root, "1400000801", "One").unwrap();
    let gui = mod_gui_dir(&root);
    assert!(!gui.join("texts_brazilian.xml").exists());
    fs::copy(
        gui.join("texts_english.xml"),
        gui.join("texts_brazilian.xml"),
    )
    .unwrap();

    let report = add_gui_text(&root, "1400000802", "Two").unwrap();
    assert_eq!(report.written_files.len(), 12);
    assert_mod_entries(
        &gui.join("texts_brazilian.xml"),
        &[("1400000801", "One"), ("1400000802", "Two")],
    );
    assert!(
        !gui.join("texts_portuguese.xml").exists(),
        "no new file for a language the game cannot show"
    );

    let report = remove_gui_text(&root, "1400000801").unwrap();
    assert_eq!(report.changed_files.len(), 12);
    assert!(report.missing_files.is_empty());
    assert_mod_entries(&gui.join("texts_brazilian.xml"), &[("1400000802", "Two")]);

    // SAVELANGUAGES writes the same text into every file of the folder.
    let mut dictionary = GameTextDictionary::new();
    let input = SaveLanguageInput::new("", "Name", "", "", "1400000803", "1400000804");
    let report = dictionary.save_languages_in_dir(&gui, &input).unwrap();
    assert_eq!(report.files.len(), 12);
    assert_eq!(
        read_file(&gui.join("texts_brazilian.xml")),
        read_file(&gui.join("texts_english.xml"))
    );
    assert!(!gui.join("texts_portuguese.xml").exists());
}

#[test]
fn update_text_all_languages_uses_windows_folder_order() {
    let temp = scratch_dir();
    let gui = temp.path().join("gui");
    let names = [
        "texts_-m.xml",
        "texts_1.xml",
        "texts_a.xml",
        "texts_B1.xml",
        "texts_b10.xml",
        "texts_b9.xml",
        "texts_k.xml",
        "texts__u.xml",
    ];
    for name in names {
        write_file(&gui.join(name), "<ModOps></ModOps>");
    }
    let mut dictionary = GameTextDictionary::new();
    dictionary.add_text("1400000600", "Session One");
    let report = dictionary
        .update_text_in_all_language_files(&gui, "1400000600")
        .unwrap();
    let updated: Vec<String> = report
        .updated_files
        .iter()
        .map(|path| path.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    assert_eq!(updated, names);
}

#[test]
fn other_text_files_lists_in_windows_folder_order() {
    let temp = scratch_dir();
    let gui = temp.path().join("gui");
    let names = [
        "texts_-m.xml",
        "texts_1.xml",
        "texts_a.xml",
        "texts_B1.xml",
        "texts_b10.xml",
        "texts_b9.xml",
        "texts_k.xml",
        "texts__u.xml",
    ];
    for name in names {
        write_file(&gui.join(name), "<ModOps></ModOps>");
    }
    let found: Vec<String> = other_text_files(&gui)
        .into_iter()
        .map(|path| path.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    assert_eq!(found, names);
}
