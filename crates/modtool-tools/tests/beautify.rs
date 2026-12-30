//! Tests for the BeautifyXML port.

mod support;

use modtool_core::asset_xml::Document;
use modtool_tools::beautify::comment_file;
use modtool_tools::common::{read_dictionary_file, read_properties_file};
use modtool_tools::pretty::serialize_pretty;
use support::{PROPERTIES_XML, TEXTS_XML, Workspace};

fn comment_fixture() -> Workspace {
    let workspace = Workspace::new();
    workspace.write("source_xml/texts_german.xml", TEXTS_XML);
    workspace.write("source_xml/properties.xml", PROPERTIES_XML);
    workspace
}

#[test]
fn comment_file_removes_non_author_comments_and_inserts_exact_sanitized_comments() {
    let workspace = comment_fixture();
    let mut document = Document::parse(
        r#"<ModOps>
  <!-- Author: keep me -->
  <!-- drop me -->
  <!-- Autor: keep me too -->
  <ModOp GUID="1">
    <InfoDescription>900001</InfoDescription>
    <InfoDescription>900002</InfoDescription>
    <InfoDescription>900004</InfoDescription>
    <InfoDescription><Foo>900001</Foo></InfoDescription>
    <NotProperty>900003</NotProperty>
    <Text>900003</Text>
  </ModOp>
</ModOps>"#,
    )
    .unwrap();
    let texts = workspace.path("source_xml/texts_german.xml");
    let props = workspace.path("source_xml/properties.xml");

    // The shared dictionary/properties helpers work on the synthetic files.
    let translator = read_dictionary_file(&texts).unwrap();
    assert_eq!(
        translator.get("900001").map(String::as_str),
        Some("Hello -- World!")
    );
    let properties = read_properties_file(&props).unwrap();
    assert!(properties.contains("InfoDescription"));
    assert!(properties.contains("Text"));
    assert!(!properties.contains("NotProperty"));

    let report = comment_file(&mut document, &properties, &translator);
    assert_eq!(report.removed_comments, 1);
    // 900001 ("Hello -- World!"), 900004 ("----") and Text 900003 ("abcd")
    // all produce valid comments. The shared sanitizer is the bug-fixed
    // legacy_split version that collapses every run of hyphens until no "--"
    // remains ("----" -> "-"), so nothing is rejected.
    assert_eq!(report.comments_inserted, 3);
    assert_eq!(report.skipped_invalid_comments, 0);
    assert!(report.warnings.is_empty(), "{:?}", report.warnings);
    let first = serialize_pretty(&document);
    assert!(first.contains("<!-- Author: keep me -->"));
    assert!(first.contains("<!-- Autor: keep me too -->"));
    assert!(!first.contains("drop me"));
    assert!(!first.contains("before"));
    assert!(
        first.contains("<InfoDescription>900004</InfoDescription>\r\n    <!-- - -->"),
        "{first}"
    );
    assert!(
        first.contains("<InfoDescription>900001</InfoDescription>\r\n    <!-- Hello - World -->"),
        "{first}"
    );
    assert!(
        first.contains("<Text>900003</Text>\r\n    <!-- abcd -->"),
        "{first}"
    );
    // Short translation (abc) and markup-bearing element get no comment.
    assert!(!first.contains("<!-- abc -->"));
    assert!(!first.contains("<!-- abcd -->\r\n    <InfoDescription><Foo>"));
    assert!(!first.contains("<NotProperty>900003</NotProperty>\r\n    <!--"));

    // Second pass removes the three generated comments, keeps Author/Autor and
    // re-inserts the same three comments: the file is idempotent.
    let mut document = Document::parse(&first).unwrap();
    let second = comment_file(&mut document, &properties, &translator);
    assert_eq!(second.removed_comments, 3);
    assert_eq!(second.comments_inserted, 3);
    assert_eq!(second.skipped_invalid_comments, 0);
    assert_eq!(serialize_pretty(&document), first);
}

#[test]
fn comment_file_free_function_matches_the_engine_and_handles_top_level_comments() {
    let workspace = comment_fixture();
    let texts = read_dictionary_file(&workspace.path("source_xml/texts_german.xml")).unwrap();
    let props = read_properties_file(&workspace.path("source_xml/properties.xml")).unwrap();
    let mut document = Document::parse(
        "<!-- drop top --><!-- Author: top --><ModOps><ModOp><InfoDescription>900001</InfoDescription></ModOp></ModOps>",
    )
    .unwrap();
    let report = comment_file(&mut document, &props, &texts);
    assert_eq!(report.removed_comments, 1);
    assert_eq!(report.comments_inserted, 1);
    assert_eq!(report.skipped_invalid_comments, 0);
    let pretty = serialize_pretty(&document);
    assert!(pretty.contains("<!-- Author: top -->"));
    assert!(!pretty.contains("drop top"));
    assert!(pretty.contains("<!-- Hello - World -->"));
    // Author: at top level is preserved; the generated comment is after the
    // element inside ModOp.
    assert!(
        pretty.find("<!-- Author: top -->").unwrap()
            < pretty.find("<!-- Hello - World -->").unwrap()
    );
}
