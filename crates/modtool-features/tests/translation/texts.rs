use super::*;

// ---------------------------------------------------------------------------
// Game text dictionaries
// ---------------------------------------------------------------------------

#[test]
fn a_text_table_keeps_numbered_lines_and_the_first_text() {
    let temp = scratch_dir();
    let table = temp.path().join("texts_English.cache");
    write_file(
        &table,
        "\u{FEFF}80154->Imperial Command Ship\r\n2->Coal & Coke\r\n2->later\r\nname->x\r\n0->zero\r\n13->\r\n\
         14->Zero\u{200B}Width -> kept",
    );
    let texts = read_text_table(&table).unwrap();
    let mut found: Vec<_> = texts
        .iter()
        .map(|(id, text)| (id.as_str(), text.as_str()))
        .collect();
    found.sort();
    assert_eq!(
        found,
        [
            ("13", ""),
            ("14", "ZeroWidth -> kept"),
            ("2", "Coal & Coke"),
            ("80154", "Imperial Command Ship"),
        ]
    );
}

/// The English file of the game has 1,013 of these; object 192423 is a list of buildings.
#[test]
fn the_mark_for_a_text_never_written_is_no_text() {
    let temp = scratch_dir();
    let table = temp.path().join("texts_English.cache");
    write_file(
        &table,
        "192423->\u{c2}\u{a7}--192423--\u{c2}\u{a7}\r\n192424->All Production Buildings\r\n",
    );
    let texts = read_text_table(&table).unwrap();
    assert_eq!(texts.len(), 1);
    assert_eq!(
        texts.get("192424").map(String::as_str),
        Some("All Production Buildings")
    );

    let xml_path = temp.path().join("texts_english.xml");
    write_file(
        &xml_path,
        "<TextExport><Texts>\
         <Text><GUID>192423</GUID><Text>\u{c2}\u{a7}--192423--\u{c2}\u{a7}</Text></Text>\
         <Text><GUID>192424</GUID><Text>All Production Buildings</Text></Text>\
         </Texts></TextExport>",
    );
    let mut dictionary = GameTextDictionary::new();
    let report = dictionary.load_game_texts_xml(&xml_path).unwrap();
    assert_eq!(
        (report.entries_read, report.skipped, report.never_written),
        (1, 0, 1)
    );
    assert_eq!(dictionary.get("192423"), None);
    assert_eq!(dictionary.original_text("192423"), None);
    assert_eq!(dictionary.text_for_id("192423"), "192423");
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
