use super::*;

// ---------------------------------------------------------------------------
// Names, cleaning and lookups
// ---------------------------------------------------------------------------

#[test]
fn name_table_textforid_and_clean_string() {
    let mut names = NameTable::new();
    names.insert("100", "Alpha &amp; Beta");
    assert_eq!(names.text_for_id("100"), "Alpha & Beta");
    assert_eq!(names.text_for_id("999"), "999");
    assert_eq!(names.text_for_id("0"), "");
    assert_eq!(names.text_for_id(""), "");

    assert_eq!(clean_string("My Menu 1.0"), "my_menu_1_0");
    assert_eq!(clean_string("ÄÖÜ / x"), "aeoeue___x");
    assert_eq!(clean_string("A|B?C\\D/E@F"), "abcd_e_f");
    assert_eq!(clean_string("a/b"), "a_b");
    assert_eq!(clean_string("x*y:z"), "xyz");
    assert_eq!(clean_string(""), "");
}
