use super::*;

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
    // 58,682 entries, of which 1,013 are the game's mark for a text that was never written.
    assert_eq!(english_dictionary.original_len(), 57_669);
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
    use modtool_features::{buildmenu, editors};
    for (name, clean) in [("A;B c", "a;b_c"), ("Ä?ß.é", "aess_e")] {
        assert_eq!(buildmenu::clean_string(name), clean);
        assert_eq!(editors::clean_string(name, 1), clean);
    }
}
