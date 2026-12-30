use super::*;

// ---------------------------------------------------------------------------
// Zeroing / defaults
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// Farm load / round-trip / surgical save
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// Factory load / round-trip / surgical save
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// SlotFactoryBuilding7 / CHECKSLOTOPTIONS / work areas
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// Text/table helpers
// ---------------------------------------------------------------------------

#[test]
fn autoit_text_and_table_helpers() {
    let names = names_from(&[
        ("1", "One &amp; Two"),
        ("1400000100", "Grain Farm"),
        ("no_fertility", "No fertility"),
        ("900", "Menu A"),
        ("710", "Chain B"),
    ]);
    assert_eq!(text_for_id(&names, "1"), "One & Two");
    assert_eq!(text_for_id(&names, "0"), "");
    assert_eq!(text_for_id(&names, "42"), "42");
    assert_eq!(text_for_id(&names, "no_fertility"), "No fertility");
    assert_eq!(clean_string("Grain Farm", 1), "grain_farm");
    assert_eq!(clean_string("Größe 2", 1), "groesse_2");
    assert_eq!(clean_string("Ärger/Test?", 1), "aerger_test");
    assert_eq!(clean_string("Grain Farm", 2), "Grain Farm");
    assert_eq!(clean_string("Grain Farm", 0), "Grain Farm");
    assert_eq!(clean_string("a@b.c", 0), "a_b_c");
    assert_eq!(
        clean_string("a|b?c\\d/e\"f*g'h<i=j>k:l,m", 0),
        "abcd-efghijklm"
    );
    assert_eq!(
        mod_icon_filename("Grain Farm"),
        "data/modgraphics/icons/icon_grain_farm.png"
    );
    assert_eq!(
        parse_list_ids("1010569 [Potato].xml\n5000000 [Old World].xml\n"),
        vec!["1010569", "5000000"]
    );
    assert_eq!(parse_list_ids("header\n\n"), Vec::<String>::new());
    assert_eq!(farm_field_clone_folder("My Field"), "field_my_field");
    assert_eq!(
        farm_field_clone_folder("Ärger / Test"),
        "field_aerger___test"
    );
}

#[test]
fn clean_string_keeps_xml_suffix_and_mode_edges() {
    // CLEANSTRING maps '.' -> '_' at 44146 before the dead ".xml" removal at
    // 44150/44170: the source order is kept, so ".xml" survives as "_xml" in
    // every mode (parity with translation::clean_string).
    assert_eq!(clean_string("My Fancy Icon.xml", 1), "my_fancy_icon_xml");
    assert_eq!(clean_string("My Fancy Icon.xml", 2), "My Fancy Icon_xml");
    assert_eq!(clean_string("My Fancy Icon.xml", 0), "My Fancy Icon_xml");
    assert_eq!(clean_string("A.B.xml", 1), "a_b_xml");
    assert_eq!(clean_string("A.B.xml", 2), "A_B_xml");
    assert_eq!(clean_string("x.XML", 1), "x_xml");
    assert_eq!(clean_string("x.XML", 2), "x_XML");
    assert_eq!(clean_string("x.xml", 2), "x_xml");
    assert_eq!(clean_string("x.xml", 3), "x_xml");

    // LOW=1: punctuation table, spaces, umlaut/é transliteration, lower-case,
    // then every character outside [0-9a-z_] becomes '_'.
    assert_eq!(clean_string("Ärger/Über?*", 1), "aerger_ueber");
    assert_eq!(clean_string("ÄPFEL 2.XML", 1), "aepfel_2_xml");
    assert_eq!(clean_string("ÄÖÜäöüßé", 1), "aeoeueaeoeuesse");
    assert_eq!(clean_string("Name ", 1), "name_");
    assert_eq!(clean_string("  Name  ", 1), "__name__");
    assert_eq!(clean_string("a/b", 1), "a_b");
    assert_eq!(clean_string("É", 1), "_");
    assert_eq!(clean_string("中文", 1), "__");

    // LOW=2: punctuation table + umlaut/é transliteration only; keeps case,
    // spaces, trailing spaces and other characters without sanitisation.
    assert_eq!(clean_string("Ärger Über.xml", 2), "Aerger Ueber_xml");
    assert_eq!(clean_string("ÄÖÜäöüßé", 2), "AeOeUeaeoeuesse");
    assert_eq!(clean_string("Farm.Icon.XML", 2), "Farm_Icon_XML");
    assert_eq!(clean_string("Name ", 2), "Name ");
    assert_eq!(clean_string("  Name  ", 2), "  Name  ");
    assert_eq!(clean_string("a/b", 2), "a-b");
    assert_eq!(clean_string("É", 2), "É");
    assert_eq!(clean_string("中文", 2), "中文");

    // LOW=0 (and any value outside 1/2): generic punctuation table only.
    assert_eq!(clean_string("Ärger Über.xml", 0), "Ärger Über_xml");
    assert_eq!(clean_string("a/b*c?.xml", 0), "a-bc_xml");
    assert_eq!(clean_string("A B", 0), "A B");
    assert_eq!(clean_string("Name ", 0), "Name ");
    assert_eq!(clean_string("ÄÖÜ", 0), "ÄÖÜ");
    assert_eq!(clean_string("x.xml", 3), "x_xml");
    assert_eq!(clean_string("Farm.Icon.XML", 3), "Farm_Icon_XML");

    // Empty strings stay empty in every mode.
    assert_eq!(clean_string("", 0), "");
    assert_eq!(clean_string("", 1), "");
    assert_eq!(clean_string("", 2), "");
    assert_eq!(clean_string("", 3), "");
}
