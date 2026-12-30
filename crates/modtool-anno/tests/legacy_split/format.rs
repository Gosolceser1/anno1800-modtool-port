use super::*;

// ---------------------------------------------------------------------------
// formatXML: comments, sanitization, serialization
// ---------------------------------------------------------------------------

#[test]
fn comment_sanitizer_follows_the_csharp_regex_and_character_rules() {
    // (1) Hyphen runs collapse, `!` is removed, result is space-wrapped.
    assert_eq!(sanitize_comment_text("Hello -- World!"), " Hello - World ");
    // (2) Windows Path.GetInvalidFileNameChars() -> `_`, `!` removed.
    assert_eq!(
        sanitize_comment_text("A \"quote\" / path? | star * -- bang!"),
        " A _quote_ _ path_ _ star _ - bang "
    );
    // (3) Characters outside U+0020..U+00FF are removed; Latin-1 is kept.
    assert_eq!(sanitize_comment_text("a\u{6f22}\u{5b57}b"), " ab ");
    assert_eq!(
        sanitize_comment_text("Gr\u{fc}\u{df}e"),
        " Gr\u{fc}\u{df}e "
    );
    // (4) Fixed C# defect: a run of three or more hyphens used to leave `--`
    // after one pass, making the comment illegal. All runs now collapse.
    assert_eq!(sanitize_comment_text("---"), " - ");
    assert_eq!(sanitize_comment_text("a----b"), " a-b ");
    // (5) 128-character limit + "..." and space wrapping; exactly 128 has no ellipsis.
    let exactly_128 = "y".repeat(128);
    assert_eq!(
        sanitize_comment_text(&exactly_128),
        format!(" {exactly_128} ")
    );
    let longer = "z".repeat(140);
    assert_eq!(
        sanitize_comment_text(&longer),
        format!(" {}... ", "z".repeat(128))
    );
    // (6) Control characters are invalid filename chars, so they become `_`
    // instead of being stripped by the regex (C# replaces before the regex).
    assert_eq!(sanitize_comment_text("a\tb\nc"), " a_b_c ");
}

#[test]
fn comments_use_translations_and_skip_short_names_in_the_pipeline() {
    let fixture = Fixture::new();
    let mut options = fixture.options(&["Guildhouse"]);
    options.comments = true;
    let summary = run_legacy_split(&options).unwrap();
    // 1001: InfoDescription 900001 -> "Hello -- World!".
    // 1003: InfoDescription 900003 -> "abcd" (4 chars, inserted).
    // 1004 and the other assets have no translatable property elements.
    assert_eq!(summary.comments_inserted, 2);
    let out = fixture.out();

    let text_1001 = fs::read_to_string(out.join("1001 [guild_origin].xml")).unwrap();
    assert!(
        text_1001.contains(
            "<InfoDescription>900001</InfoDescription>\r\n          <!-- Hello - World -->"
        ),
        "{text_1001}"
    );
    let text_1002 = fs::read_to_string(out.join("1002 [Bad_Name_Test_].xml")).unwrap();
    // Translation "abc" has length 3 and is skipped (`<= 3`).
    assert!(!text_1002.contains("<!--"), "{text_1002}");
    assert!(text_1002.contains("<InfoDescription>900002</InfoDescription>"));
    let text_1003 = fs::read_to_string(out.join("1003 [1003].xml")).unwrap();
    assert!(text_1003.contains("<!-- abcd -->"), "{text_1003}");
    // Without -c there are no comments at all.
    let fixture2 = Fixture::new();
    let summary = run_legacy_split(&fixture2.options(&["Guildhouse"])).unwrap();
    assert_eq!(summary.comments_inserted, 0);
    let plain = fs::read_to_string(fixture2.out().join("1001 [guild_origin].xml")).unwrap();
    assert!(!plain.contains("<!--"));
}

#[test]
fn serialization_reproduces_net_xmldocument_save_formatting() {
    let fixture = Fixture::new();
    let options = fixture.options(&["SerializationSample"]);
    let summary = run_legacy_split(&options).unwrap();
    assert_eq!(summary.extracted_top_level, 1);
    assert_eq!(summary.merged_template_assets, 0);
    assert_eq!(summary.formatted_files, 1);
    let actual = fs::read_to_string(fixture.out().join("6006 [ser].xml")).unwrap();
    let expected_lf = r#"<ModOps>
  <ModOp GUID="6006" Type="Replace" Path="/">
    <Asset>
      <Template>SerializationSample</Template>
      <Values>
        <Standard>
          <GUID>6006</GUID>
          <Name>ser</Name>
        </Standard>
        <Flags>
          <ExplicitEmpty />
          <SelfClosing />
          <Mixed>text <Bold>bold</Bold> tail</Mixed>
          <InlineComment>x<!-- note -->y</InlineComment>
          <Quoted attr="a&amp;b&quot;c">v</Quoted>
          <CData><![CDATA[cd <data>]]></CData>
          <Block>
            <!-- kept -->
          </Block>
        </Flags>
      </Values>
    </Asset>
  </ModOp>
</ModOps>"#;
    let expected = expected_lf.replace('\n', "\r\n");
    assert_eq!(actual, expected);
    assert!(!actual.contains("<?xml"));
    assert!(actual.ends_with("</ModOps>"));
    assert!(!actual.ends_with('\n'));
    // The XML declaration from assets.xml is not carried into split files.
    assert_eq!(
        serialize_legacy_document(&Document::parse("<a />").unwrap()),
        "<a />"
    );
}
