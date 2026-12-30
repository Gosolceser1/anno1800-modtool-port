use super::*;

#[test]
fn comment_sanitizer_removes_invalid_sequences() {
    assert_eq!(xml_comment_text("Plain Name"), "Plain Name");
    assert_eq!(xml_comment_text("A -- B"), "A - B");
    assert_eq!(xml_comment_text("Trailing-"), "Trailing");
    assert_eq!(xml_comment_text("multi\nline\tname"), "multi line name");
    assert_eq!(xml_comment_text("bad\u{0}\u{1}name"), "badname");
    assert_eq!(xml_comment_text("---"), "");
}

#[test]
fn numeric_text_helpers_are_lenient_but_typed() {
    assert_eq!(parse_guid_text(" 015000002 "), Some(Guid::new(15_000_002)));
    assert_eq!(parse_guid_text("0"), Some(Guid::new(0)));
    assert_eq!(parse_guid_text("-1"), None);
    assert_eq!(parse_guid_text("abc"), None);
    assert_eq!(parse_u32_text(" 007 "), Some(7));
    assert_eq!(parse_u32_text("+7"), None);
    assert_eq!(parse_u32_text(""), None);
}

#[test]
fn trigger_mode_line_and_cache_mappings_cover_all_modes() {
    for mode in [
        TriggerMode::AlwaysTrue,
        TriggerMode::Population,
        TriggerMode::Objects,
        TriggerMode::Unlock,
    ] {
        assert_eq!(TriggerMode::from_radio_line(mode.radio_line()), Some(mode));
        assert_eq!(
            TriggerMode::from_cache_type(mode.cache_type().parse().unwrap()),
            Some(mode)
        );
    }
    assert_eq!(get_triggers_line(None), "0");
}
