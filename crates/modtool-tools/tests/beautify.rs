//! Tests for the BeautifyXML port.

mod support;

use std::fs;

use modtool_core::asset_xml::Document;
use modtool_tools::beautify::{BEAUTIFY_HELP, BeautifyXml, comment_file};
use modtool_tools::common::{ToolsError, read_dictionary_file, read_properties_file};
use support::{PROPERTIES_XML, TEXTS_XML, Workspace, retail_asset_dir, retail_texts_path};

fn comment_fixture() -> Workspace {
    let workspace = Workspace::new();
    workspace.write("source_xml/texts_german.xml", TEXTS_XML);
    workspace.write("source_xml/properties.xml", PROPERTIES_XML);
    workspace
}

#[test]
fn formatting_is_in_place_by_default_and_supports_destination() {
    let workspace = Workspace::new();
    let input = workspace.write(
        "work/input.xml",
        "<ModOps><ModOp GUID=\"1\"><A>x</A><Empty></Empty><Mixed> t <B>b</B> u </Mixed><Block><!-- kept --></Block></ModOp></ModOps>",
    );
    let engine = BeautifyXml::unlocalized();
    let report = engine.run(&input, false).unwrap();
    assert!(report.in_place);
    assert!(!report.comments_requested);
    assert_eq!(report.removed_comments, 0);
    let expected = "<ModOps>\r\n  <ModOp GUID=\"1\">\r\n    <A>x</A>\r\n    <Empty />\r\n    <Mixed> t <B>b</B> u </Mixed>\r\n    <Block>\r\n      <!-- kept -->\r\n    </Block>\r\n  </ModOp>\r\n</ModOps>";
    assert_eq!(workspace.read("work/input.xml"), expected);
    assert_eq!(report.output_bytes, expected.len());

    // Re-running is idempotent.
    engine.run(&input, false).unwrap();
    assert_eq!(workspace.read("work/input.xml"), expected);

    // -d:destination leaves the source untouched.
    let source = workspace.write(
        "work/source.xml",
        "<ModOps><ModOp GUID=\"2\"><A>y</A></ModOp></ModOps>",
    );
    let dest = workspace.path("work/formatted.xml");
    let report = engine.run_to(&source, &dest, false).unwrap();
    assert!(!report.in_place);
    assert_eq!(
        workspace.read("work/source.xml"),
        "<ModOps><ModOp GUID=\"2\"><A>y</A></ModOp></ModOps>"
    );
    assert_eq!(
        workspace.read("work/formatted.xml"),
        "<ModOps>\r\n  <ModOp GUID=\"2\">\r\n    <A>y</A>\r\n  </ModOp>\r\n</ModOps>"
    );

    // run_cli with -d: parses the destination.
    let cli_source = workspace.write(
        "work/cli.xml",
        "<ModOps><ModOp GUID=\"3\"><A>z</A></ModOp></ModOps>",
    );
    let cli_dest = workspace.path("work/cli_out.xml");
    let args = vec![
        cli_source.to_string_lossy().into_owned(),
        format!("-d:{}", cli_dest.display()),
    ];
    engine.run_cli(&args).unwrap();
    assert_eq!(
        workspace.read("work/cli.xml"),
        "<ModOps><ModOp GUID=\"3\"><A>z</A></ModOp></ModOps>"
    );
    assert!(workspace.read("work/cli_out.xml").contains("<A>z</A>"));

    // Fixed -d: parsing: an argument that merely contains "-d:" must not be
    // treated as a destination (C# removed its first three characters and
    // wrote to a wrong relative path such as "-d:...").
    let weird_source = workspace.write(
        "work/weird.xml",
        "<ModOps><ModOp GUID=\"4\"><A>w</A></ModOp></ModOps>",
    );
    let weird_arg = "foo-d:never_used_xyz";
    let report = engine
        .run_cli(&[
            weird_source.to_string_lossy().into_owned(),
            weird_arg.to_owned(),
        ])
        .unwrap();
    assert!(report.in_place);
    assert_eq!(report.dest, weird_source);
    assert!(workspace.read("work/weird.xml").contains("<A>w</A>"));
    assert!(!std::path::Path::new("-d:never_used_xyz").exists());
}

#[test]
fn no_arguments_returns_help_and_bad_sources_are_structured_errors() {
    let engine = BeautifyXml::unlocalized();
    let error = engine.run_cli(&[]).unwrap_err();
    match error {
        ToolsError::Help(text) => {
            assert_eq!(text, BEAUTIFY_HELP);
            assert!(text.contains("BeautifyXML 1.0"));
        }
        other => panic!("expected help, got {other:?}"),
    }
    // Missing source.
    let workspace = Workspace::new();
    let error = engine.run(&workspace.path("nope.xml"), false).unwrap_err();
    assert!(matches!(error, ToolsError::Io { .. }), "{error:?}");
    // Empty source: the tolerant parser accepts it, but BeautifyXML must not
    // "format" a rootless document (C# XmlDocument.Load throws).
    let empty = workspace.write("empty.xml", "");
    let error = engine.run(&empty, false).unwrap_err();
    assert!(
        matches!(error, ToolsError::MissingElement { .. }),
        "{error:?}"
    );
    assert_eq!(workspace.read("empty.xml"), "");
}

#[test]
fn declarations_bom_and_source_encoding_are_preserved() {
    let workspace = Workspace::new();
    let engine = BeautifyXml::unlocalized();

    // Declared UTF-8, no source BOM -> declaration kept, no BOM added.
    let declared = workspace.write(
        "declared.xml",
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<ModOps><ModOp><A>x</A></ModOp></ModOps>",
    );
    engine.run(&declared, false).unwrap();
    let bytes = fs::read(&declared).unwrap();
    assert!(bytes.starts_with(b"<?xml version=\"1.0\" encoding=\"utf-8\"?>"));
    assert!(!bytes.starts_with(&[0xEF, 0xBB, 0xBF]));

    // UTF-8 BOM without declaration -> BOM preserved (C# dropped it).
    let bom = workspace.write_bytes(
        "bom.xml",
        b"\xEF\xBB\xBF<ModOps><ModOp><A>x</A></ModOp></ModOps>",
    );
    engine.run(&bom, false).unwrap();
    let bytes = fs::read(&bom).unwrap();
    assert!(bytes.starts_with(&[0xEF, 0xBB, 0xBF, b'<']));
    assert!(!bytes.windows(5).any(|window| window == b"<?xml"));

    // Windows-1252 input keeps single-byte Latin-1 and its declaration.
    let mut cp1252 =
        b"<?xml version=\"1.0\" encoding=\"windows-1252\"?>\r\n<Root><Name>Gr".to_vec();
    cp1252.push(0xFC); // ü
    cp1252.extend_from_slice(b"</Name></Root>");
    let latin = workspace.write_bytes("latin.xml", &cp1252);
    engine.run(&latin, false).unwrap();
    let bytes = fs::read(&latin).unwrap();
    assert!(!bytes.starts_with(&[0xEF, 0xBB, 0xBF]));
    assert!(bytes.starts_with(b"<?xml version=\"1.0\" encoding=\"windows-1252\"?>"));
    assert!(bytes.contains(&0xFC));
    // CP1252 bytes are not UTF-8; decode the 0xFC explicitly for the check.
    let decoded: String = bytes
        .iter()
        .map(|byte| if *byte == 0xFC { 'ü' } else { *byte as char })
        .collect();
    assert!(decoded.contains("Grü"));

    // In-place save through -d: to the same file also keeps the encoding.
    let args = vec![latin.to_string_lossy().into_owned()];
    engine.run_cli(&args).unwrap();
    assert!(fs::read(&latin).unwrap().contains(&0xFC));
}

#[test]
fn comment_file_removes_non_author_comments_and_inserts_exact_sanitized_comments() {
    let workspace = comment_fixture();
    let source = workspace.write(
        "work/mod.xml",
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
    );
    let texts = workspace.path("source_xml/texts_german.xml");
    let props = workspace.path("source_xml/properties.xml");
    let engine = BeautifyXml::new(&texts, &props);

    // The shared dictionary/properties helpers work on the synthetic files.
    let translator = read_dictionary_file(&texts).unwrap();
    assert_eq!(
        translator.get("900001").map(String::as_str),
        Some("Hello -- World!")
    );
    // BeautifyXML's ReadDictionary/translate wrappers use the same dictionary.
    assert_eq!(
        modtool_tools::beautify::translate(&translator, "900001"),
        "Hello -- World!"
    );
    assert_eq!(
        modtool_tools::beautify::translate(&translator, "missing"),
        ""
    );
    assert_eq!(
        modtool_tools::beautify::read_dictionary(&texts).unwrap(),
        translator
    );
    assert_eq!(engine.read_dictionary().unwrap(), translator);
    let properties = read_properties_file(&props).unwrap();
    assert_eq!(engine.read_properties().unwrap(), properties);
    assert!(properties.contains("InfoDescription"));
    assert!(properties.contains("Text"));
    assert!(!properties.contains("NotProperty"));

    let report = engine.run(&source, true).unwrap();
    assert_eq!(report.removed_comments, 1);
    // 900001 ("Hello -- World!"), 900004 ("----") and Text 900003 ("abcd")
    // all produce valid comments. The shared sanitizer is the bug-fixed
    // legacy_split version that collapses every run of hyphens until no "--"
    // remains ("----" -> "-"), so nothing is rejected.
    assert_eq!(report.comments_inserted, 3);
    assert_eq!(report.skipped_invalid_comments, 0);
    assert!(report.warnings.is_empty(), "{:?}", report.warnings);
    assert!(report.property_names >= 2);
    assert!(report.translator_entries >= 6);
    let first = workspace.read("work/mod.xml");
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
    let second = engine.run(&source, true).unwrap();
    assert_eq!(second.removed_comments, 3);
    assert_eq!(second.comments_inserted, 3);
    assert_eq!(second.skipped_invalid_comments, 0);
    assert_eq!(workspace.read("work/mod.xml"), first);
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
    let pretty = modtool_tools::pretty::serialize_pretty(&document);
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

#[test]
fn resources_are_only_required_when_comments_are_requested() {
    let workspace = Workspace::new();
    let source = workspace.write("work/input.xml", "<ModOps><ModOp><A>x</A></ModOp></ModOps>");
    let dest = workspace.path("work/out.xml");
    let missing_texts = workspace.path("source_xml/texts_german.xml");
    let missing_props = workspace.path("source_xml/properties.xml");

    // Formatting without -c needs no German texts/properties at all (C# loaded
    // the dictionary unconditionally and crashed when it was missing).
    BeautifyXml::unlocalized()
        .run_to(&source, &dest, false)
        .unwrap();
    BeautifyXml::new(&missing_texts, &missing_props)
        .run_to(&source, &dest, false)
        .unwrap();

    // -c without configured resources is an explicit argument error.
    let error = BeautifyXml::unlocalized()
        .run_to(&source, &dest, true)
        .unwrap_err();
    assert!(
        matches!(error, ToolsError::InvalidArguments(_)),
        "{error:?}"
    );

    // -c with missing resources reports the missing file.
    let error = BeautifyXml::new(&missing_texts, &missing_props)
        .run_to(&source, &dest, true)
        .unwrap_err();
    match error {
        ToolsError::MissingInput(path) => assert_eq!(path, missing_texts),
        other => panic!("expected MissingInput, got {other:?}"),
    }

    // Missing properties after a present dictionary is reported separately.
    let workspace = comment_fixture();
    let source = workspace.write(
        "work/input.xml",
        "<ModOps><ModOp><InfoDescription>900001</InfoDescription></ModOp></ModOps>",
    );
    let texts = workspace.path("source_xml/texts_german.xml");
    let error = BeautifyXml::new(&texts, workspace.path("missing_properties.xml"))
        .run_to(&source, &workspace.path("work/out.xml"), true)
        .unwrap_err();
    match error {
        ToolsError::MissingInput(path) => {
            assert_eq!(path.file_name().unwrap(), "missing_properties.xml");
        }
        other => panic!("expected MissingInput, got {other:?}"),
    }

    // The destination may not overwrite the resources.
    let error = BeautifyXml::new(&texts, workspace.path("source_xml/properties.xml"))
        .run_to(&source, &texts, true)
        .unwrap_err();
    assert!(matches!(error, ToolsError::UnsafePath(_)), "{error:?}");
}

#[test]
fn run_cli_handles_comments_and_destination_arguments() {
    let workspace = comment_fixture();
    let source = workspace.write(
        "work/input.xml",
        "<ModOps><ModOp><InfoDescription>900001</InfoDescription></ModOp></ModOps>",
    );
    let dest = workspace.path("work/out.xml");
    let texts = workspace.path("source_xml/texts_german.xml");
    let props = workspace.path("source_xml/properties.xml");
    let engine = BeautifyXml::new(&texts, &props);
    let args = vec![
        source.to_string_lossy().into_owned(),
        format!("-d:{}", dest.display()),
        "-c".to_owned(),
    ];
    let report = engine.run_cli(&args).unwrap();
    assert!(report.comments_requested);
    assert_eq!(report.comments_inserted, 1);
    assert_eq!(
        workspace.read("work/input.xml"),
        "<ModOps><ModOp><InfoDescription>900001</InfoDescription></ModOp></ModOps>"
    );
    let output = workspace.read("work/out.xml");
    assert!(output.contains("<!-- Hello - World -->"));

    // -c must be an exact token; "-c:yes" is ignored.
    let source2 = workspace.write(
        "work/input2.xml",
        "<ModOps><ModOp><InfoDescription>900001</InfoDescription></ModOp></ModOps>",
    );
    let dest2 = workspace.path("work/out2.xml");
    let args = vec![
        source2.to_string_lossy().into_owned(),
        format!("-d:{}", dest2.display()),
        "-c:yes".to_owned(),
    ];
    let report = engine.run_cli(&args).unwrap();
    assert!(!report.comments_requested);
    assert_eq!(report.comments_inserted, 0);
    assert!(!workspace.read("work/out2.xml").contains("<!--"));
}

#[test]
fn real_retail_templates_format_idempotently_and_german_comments_use_real_dictionary() {
    let Some(asset_dir) = retail_asset_dir() else {
        return; // live extraction absent: skip gracefully
    };
    let Some(texts_german) = retail_texts_path("german") else {
        return;
    };
    let workspace = Workspace::new();
    let copy = workspace.path("templates.xml");
    fs::copy(asset_dir.join("templates.xml"), &copy).unwrap();
    let engine = BeautifyXml::new(&texts_german, asset_dir.join("properties.xml"));

    // Formatting the 1.4 MB retail templates.xml with the real resources.
    let report = engine.run(&copy, false).unwrap();
    assert!(report.output_bytes > 1_000_000);
    let first = fs::read(&copy).unwrap();
    // The retail file starts with a UTF-8 BOM; the port preserves it.
    assert!(first.starts_with(b"\xEF\xBB\xBF<?xml"));
    let text = String::from_utf8_lossy(&first);
    assert!(text.contains("<Templates>"));
    assert!(text.contains("ActionAddGoodsToItemContainer"));
    // Idempotent second pass.
    engine.run(&copy, false).unwrap();
    assert_eq!(fs::read(&copy).unwrap(), first);

    // Use a real German text GUID inside a whitelisted property and verify that
    // the real 9 MB dictionary/properties drive comment insertion.
    let texts_doc = Document::parse_bytes(&fs::read(&texts_german).unwrap()).unwrap();
    let mut real_guid: Option<String> = None;
    let root = texts_doc.root_element().unwrap();
    for text in texts_doc.descendants_named(root, "Text") {
        let guid = texts_doc
            .child(text, "GUID")
            .map(|node| modtool_tools::common::csharp_inner_text(&texts_doc, node));
        let value = texts_doc
            .child(text, "Text")
            .map(|node| modtool_tools::common::csharp_inner_text(&texts_doc, node));
        if let (Some(guid), Some(value)) = (guid, value)
            && !guid.is_empty()
            && value.encode_utf16().count() > 4
            && !value.contains("--")
        {
            real_guid = Some(guid);
            break;
        }
    }
    let Some(real_guid) = real_guid else {
        return;
    };
    // Confirm InfoDescription is a real properties.xml whitelist entry.
    let properties = read_properties_file(&asset_dir.join("properties.xml")).unwrap();
    assert!(properties.contains("InfoDescription"));
    let source = workspace.write(
        "real_comment.xml",
        &format!(
            "<ModOps><ModOp><Asset><Values><Standard><InfoDescription>{real_guid}</InfoDescription></Standard></Values></Asset></ModOp></ModOps>"
        ),
    );
    let report = engine.run(&source, true).unwrap();
    assert_eq!(
        report.comments_inserted, 1,
        "warnings: {:?}",
        report.warnings
    );
    let output = workspace.read("real_comment.xml");
    assert!(output.contains("<!-- "));
    assert!(output.contains("InfoDescription"));
}
