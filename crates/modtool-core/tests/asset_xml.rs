//! Integration tests for the tolerant Anno asset XML DOM.
//!
//! These tests read the bundled ModTool 5.5 distribution and (when present)
//! the extracted retail `assets.xml` strictly read-only. Nothing here writes
//! to the source corpus.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use modtool_core::asset_xml::{
    DiagnosticKind, Document, Encoding, EncodingPolicy, NodeKind, ParseLimits, ParseOptions,
    XmlError, apply_source_edits,
};

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..")
}

fn collect_files(dir: &Path, extension: &str, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<_> = entries.flatten().collect();
    entries.sort_by_key(|entry| entry.path());
    for entry in entries {
        let path = entry.path();
        if path.is_dir() {
            collect_files(&path, extension, out);
        } else if path
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case(extension))
        {
            out.push(path);
        }
    }
}

fn relative(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

fn kinds(doc: &Document) -> Vec<DiagnosticKind> {
    doc.diagnostics().iter().map(|d| d.kind()).collect()
}

fn utf16_bytes(text: &str, little_endian: bool, bom: bool) -> Vec<u8> {
    let mut out = Vec::new();
    if bom {
        if little_endian {
            out.extend_from_slice(&[0xFF, 0xFE]);
        } else {
            out.extend_from_slice(&[0xFE, 0xFF]);
        }
    }
    for unit in text.encode_utf16() {
        if little_endian {
            out.extend_from_slice(&unit.to_le_bytes());
        } else {
            out.extend_from_slice(&unit.to_be_bytes());
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Tolerant parsing: empty files, plain text and fragments
// ---------------------------------------------------------------------------

#[test]
fn empty_text_and_plain_text_documents() {
    let empty = Document::parse("").unwrap();
    assert_eq!(empty.node_count(), 0);
    assert_eq!(empty.root_element(), None);
    assert_eq!(empty.root_elements().count(), 0);
    assert_eq!(empty.stats(), Default::default());
    assert_eq!(empty.to_string(), "");
    assert_eq!(empty.to_bytes(), b"");
    assert_eq!(kinds(&empty), vec![DiagnosticKind::MissingRootElement]);
    assert!(!empty.is_well_formed());
    assert!(matches!(
        Document::parse_strict(""),
        Err(XmlError::Syntax { .. })
    ));

    // The 147 trigger records in the bundled corpus are plain text with an
    // `.xml` extension; tolerant parsing keeps them as document text.
    let plain = "1\n5\n1\n15000002\n1\n4\n1\n15000002\n\n\n\n";
    let doc = Document::parse(plain).unwrap();
    assert_eq!(doc.root_element(), None);
    assert_eq!(doc.node_count(), 1);
    assert_eq!(doc.text_content(doc.root()).as_deref(), Some(plain));
    assert_eq!(doc.to_string(), plain);
    assert_eq!(doc.to_bytes(), plain.as_bytes());
    assert_eq!(
        kinds(&doc),
        vec![
            DiagnosticKind::TextOutsideRoot,
            DiagnosticKind::MissingRootElement
        ]
    );
    assert!(Document::parse_strict(plain).is_err());
}

#[test]
fn multiple_roots_and_stray_end_tags_are_preserved() {
    // Shaped like the bundled `res/product.xml` fragment.
    let fragment = "<Values>@Template<X/><Y></Y></Values></Asset></ModOp><ModOp Type=\"add\" GUID='7' Path=\"/\"><Item/></ModOp></ModOps>";
    let doc = Document::parse(fragment).unwrap();
    assert_eq!(doc.to_string(), fragment);
    assert_eq!(doc.root_elements().count(), 2);
    let roots: Vec<_> = doc.root_elements().collect();
    assert_eq!(doc.name(roots[0]), Some("Values"));
    assert_eq!(doc.name(roots[1]), Some("ModOp"));
    assert_eq!(doc.text_content(roots[0]).as_deref(), Some("@Template"));
    assert_eq!(doc.attr(roots[1], "GUID").as_deref(), Some("7"));
    assert_eq!(
        kinds(&doc),
        vec![
            DiagnosticKind::StrayEndTag,
            DiagnosticKind::StrayEndTag,
            DiagnosticKind::MultipleRootElements,
            DiagnosticKind::StrayEndTag
        ]
    );
    let stats = doc.stats();
    assert_eq!(stats.stray_end_tags, 3);
    assert_eq!(stats.elements, 5);
    assert_eq!(stats.raw_markup_nodes, 0);
    assert!(!doc.is_well_formed());
    assert!(matches!(
        Document::parse_strict(fragment),
        Err(XmlError::Syntax { .. })
    ));

    // A stray end tag nested inside a still-open element stays in place.
    let nested = "<a><b></c></b></a>";
    let doc = Document::parse(nested).unwrap();
    assert_eq!(doc.to_string(), nested);
    assert_eq!(kinds(&doc), vec![DiagnosticKind::StrayEndTag]);
    let root = doc.root_element().unwrap();
    let b = doc.child(root, "b").unwrap();
    let stray: Vec<_> = doc
        .children(b)
        .filter(|&child| doc.node_kind(child) == Some(NodeKind::StrayEndTag))
        .collect();
    assert_eq!(stray.len(), 1);
    assert_eq!(doc.raw_markup(stray[0]), Some("</c>"));
}

#[test]
fn unclosed_and_mismatched_elements_are_recovered() {
    // Shaped like the bundled `res/text_correction_chinese.xml` (unclosed root).
    let broken = "<TextExport>\n  <Texts>\n    <Text><GUID>1</GUID><Text>城市北极</Text></Text>\n  </Texts>\n<TextExport>";
    let doc = Document::parse(broken).unwrap();
    assert_eq!(doc.to_string(), broken);
    assert_eq!(doc.root_elements().count(), 1);
    assert_eq!(
        kinds(&doc),
        vec![
            DiagnosticKind::UnclosedElement,
            DiagnosticKind::UnclosedElement
        ]
    );
    let stats = doc.stats();
    assert_eq!(stats.elements, 6);
    assert_eq!(stats.max_depth, 4);
    // Indentation + "1" + "城市北极": 6 text nodes in this small fragment.
    assert_eq!(stats.text_nodes, 6);
    assert!(Document::parse_strict(broken).is_err());

    // A mismatched end tag closes intermediate elements implicitly and keeps
    // the original bytes.
    let mismatched = "<a><b></a>";
    let doc = Document::parse(mismatched).unwrap();
    assert_eq!(doc.to_string(), mismatched);
    assert_eq!(
        kinds(&doc),
        vec![
            DiagnosticKind::MismatchedEndTag,
            DiagnosticKind::UnclosedElement
        ]
    );
    let root = doc.root_element().unwrap();
    let b = doc.child(root, "b").unwrap();
    assert_eq!(doc.text_content(b).as_deref(), Some(""));
    assert!(Document::parse_strict(mismatched).is_err());

    // Mismatched end tag that closes an ancestor, followed by a stray close.
    let crossed = "<a><b></a></b>";
    let doc = Document::parse(crossed).unwrap();
    assert_eq!(doc.to_string(), crossed);
    assert!(kinds(&doc).contains(&DiagnosticKind::MismatchedEndTag));
    assert!(kinds(&doc).contains(&DiagnosticKind::StrayEndTag));
}

// ---------------------------------------------------------------------------
// Anno `</>` empty closing tag
// ---------------------------------------------------------------------------

#[test]
fn anno_empty_closing_tag_roundtrips_and_is_structural() {
    let xml = "<AssetList>\n  <Value></>\n  <Other>text</>\n  <Flag><Item/></>\n</AssetList>";
    let doc = Document::parse_strict(xml).unwrap();
    assert!(doc.is_well_formed());
    let root = doc.root_element().unwrap();
    assert_eq!(doc.name(root), Some("AssetList"));
    let value = doc.child(root, "Value").unwrap();
    assert_eq!(doc.node_kind(value), Some(NodeKind::Element));
    assert_eq!(doc.text_content(value).as_deref(), Some(""));
    assert_eq!(
        doc.text_content(doc.child(root, "Other").unwrap())
            .as_deref(),
        Some("text")
    );
    assert_eq!(
        doc.child_elements(doc.child(root, "Flag").unwrap()).count(),
        1
    );
    assert_eq!(doc.stats().elements, 5);
    assert_eq!(doc.to_string(), xml);
    assert_eq!(doc.to_bytes(), xml.as_bytes());

    // `</>` closes the innermost open element, so nested empty closes unwind
    // one level each.
    let nested = "<a><b><c></></></a>";
    let doc = Document::parse_strict(nested).unwrap();
    assert_eq!(doc.to_string(), nested);
    let root = doc.root_element().unwrap();
    let b = doc.child(root, "b").unwrap();
    let c = doc.child(b, "c").unwrap();
    assert_eq!(doc.child_elements(c).count(), 0);

    // `</>` without an open element is preserved as a stray end tag.
    let stray = "</><a/>";
    let doc = Document::parse(stray).unwrap();
    assert_eq!(doc.to_string(), stray);
    assert_eq!(doc.stats().stray_end_tags, 1);
    assert_eq!(kinds(&doc), vec![DiagnosticKind::StrayEndTag]);
    assert!(Document::parse_strict(stray).is_err());

    // Editing an element closed with `</>` keeps the Anno closing tag.
    let mut doc = Document::parse("<R><V><I/></></R>").unwrap();
    let root = doc.root_element().unwrap();
    let value = doc.child(root, "V").unwrap();
    doc.set_text_content(value, "x").unwrap();
    assert_eq!(doc.to_string(), "<R><V>x</></R>");

    // A regular explicit close tag with whitespace is kept verbatim.
    let spaced = "<a></a >";
    let doc = Document::parse_strict(spaced).unwrap();
    assert_eq!(doc.to_string(), spaced);
}

// ---------------------------------------------------------------------------
// Comments, attributes, entities, CDATA, PIs, declarations
// ---------------------------------------------------------------------------

#[test]
fn comments_attributes_entities_cdata_pi_and_declaration() {
    let xml = "<?xml version=\"1.0\" encoding=\"UTF-8\" ?>\n<!-- header -->\n<Root a='one &amp; two' b = \"2\" c=\"&lt;x&gt; &quot;q&quot; &#65;&#x42;\">\n  <T>Tom &amp; Jerry &lt;3&gt; &#65; &quot;q&quot; &apos;s&apos;</T>\n  <C><![CDATA[<raw & stuff>]]></C>\n  <?target some data?>\n</Root>\n<!-- footer -->\n";
    let doc = Document::parse_strict(xml).unwrap();
    assert!(doc.diagnostics().is_empty());
    let root = doc.root_element().unwrap();
    assert_eq!(doc.name(root), Some("Root"));

    // Attributes: decoded values, raw spelling preserved by round-trip.
    assert_eq!(doc.attrs(root).len(), 3);
    assert_eq!(doc.attrs(root)[0].name(), "a");
    assert_eq!(doc.attrs(root)[0].value().as_ref(), "one & two");
    assert_eq!(doc.attr(root, "a").as_deref(), Some("one & two"));
    assert_eq!(doc.attr(root, "b").as_deref(), Some("2"));
    assert_eq!(doc.attr(root, "c").as_deref(), Some("<x> \"q\" AB"));
    assert!(doc.has_attr(root, "c"));
    assert!(!doc.has_attr(root, "missing"));
    assert_eq!(doc.attr(root, "missing"), None);

    // Entity references decode on access.
    assert_eq!(
        doc.child_text(root, "T").as_deref(),
        Some("Tom & Jerry <3> A \"q\" 's'")
    );
    assert_eq!(
        doc.path_text(root, &["T"]).as_deref(),
        Some("Tom & Jerry <3> A \"q\" 's'")
    );
    assert_eq!(doc.child_text(root, "missing"), None);

    // CDATA content is returned verbatim.
    let c_element = doc.child(root, "C").unwrap();
    assert_eq!(doc.node_kind(c_element), Some(NodeKind::Element));
    assert!(doc.to_string().contains("<C><![CDATA[<raw & stuff>]]></C>"));
    let cdata = doc.first_child(c_element).unwrap();
    assert_eq!(doc.node_kind(cdata), Some(NodeKind::CData));
    assert_eq!(doc.text_content(cdata).as_deref(), Some("<raw & stuff>"));
    assert_eq!(
        doc.text_content(c_element).as_deref(),
        Some("<raw & stuff>")
    );

    // Comments at both document and element level.
    let comments: Vec<String> = doc
        .children(doc.root())
        .filter(|&node| doc.node_kind(node) == Some(NodeKind::Comment))
        .map(|node| doc.comment(node).unwrap().to_owned())
        .collect();
    assert_eq!(comments, vec![" header ", " footer "]);

    // Inner comments are counted and preserved.
    assert_eq!(doc.stats().comments, 2);
    assert_eq!(doc.stats().cdata_nodes, 1);
    assert_eq!(doc.stats().processing_instructions, 1);
    assert_eq!(doc.stats().declarations, 1);
    assert_eq!(doc.stats().elements, 3);
    assert_eq!(doc.stats().attributes, 3);

    // XML declaration and processing instruction accessors.
    assert_eq!(
        doc.xml_declaration(),
        Some(" version=\"1.0\" encoding=\"UTF-8\" ")
    );
    let pi = doc
        .children(root)
        .find(|&node| doc.node_kind(node) == Some(NodeKind::ProcessingInstruction))
        .unwrap();
    assert_eq!(
        doc.processing_instruction(pi),
        Some(("target", "some data"))
    );

    // The lexical spelling of every entity is untouched by round-trip.
    assert_eq!(doc.to_string(), xml);
    assert_eq!(doc.to_bytes(), xml.as_bytes());
    assert!(doc.to_string().contains("&#65;"));
    assert!(doc.to_string().contains("&apos;s&apos;"));
    assert!(doc.to_string().contains("a='one &amp; two'"));
    assert!(doc.to_string().contains("b = \"2\""));
}

#[test]
fn unknown_entities_are_never_expanded_or_lost() {
    let xml = "<R a=\"&bogus;\">&nbsp;&amp;&unknown;</R>";
    let doc = Document::parse(xml).unwrap();
    let root = doc.root_element().unwrap();
    assert_eq!(doc.attr(root, "a").as_deref(), Some("&bogus;"));
    assert_eq!(doc.text_content(root).as_deref(), Some("&nbsp;&&unknown;"));
    assert_eq!(doc.to_string(), xml);
    assert_eq!(
        kinds(&doc),
        vec![DiagnosticKind::UnknownEntity, DiagnosticKind::UnknownEntity]
    );
    // Strict mode treats undeclared/unknown entities as malformed.
    assert!(matches!(
        Document::parse_strict(xml),
        Err(XmlError::Syntax { .. })
    ));
}

// ---------------------------------------------------------------------------
// DTD / external entity safety
// ---------------------------------------------------------------------------

#[test]
fn dtd_and_entity_declarations_are_refused() {
    let attacks = [
        "<!DOCTYPE AssetList><AssetList/>",
        "<?xml version=\"1.0\"?><!DOCTYPE foo [<!ENTITY xxe SYSTEM \"file:///c:/windows/win.ini\">]><foo>&xxe;</foo>",
        "<!DOCTYPE lolz [<!ENTITY lol \"lol\"><!ENTITY lol2 \"&lol;&lol;&lol;&lol;\">]><lolz>&lol2;</lolz>",
        "<!ENTITY x \"y\"><a/>",
        "<!ELEMENT a ANY><a/>",
        "<!ATTLIST a b CDATA #IMPLIED><a/>",
        "<!NOTATION n SYSTEM \"x\"><a/>",
        // A DTD marker hidden after a malformed region is refused as well.
        "<a><b <!DOCTYPE x>",
        // DTD-like text inside an element's attributes (still malformed input,
        // but must never be interpreted as a declaration).
        "<a><!DOCTYPE x [<!ENTITY y \"z\">]></a>",
    ];
    for input in attacks {
        match Document::parse(input) {
            Err(XmlError::DtdForbidden { .. }) => {}
            other => panic!("tolerant parse should refuse DTD for {input:?}, got {other:?}"),
        }
        match Document::parse_strict(input) {
            Err(XmlError::DtdForbidden { .. }) => {}
            other => panic!("strict parse should refuse DTD for {input:?}, got {other:?}"),
        }
    }

    // The same markers inside comments, CDATA or attribute values are ordinary
    // character data and are accepted untouched.
    let benign = "<!-- <!DOCTYPE x> --><R><![CDATA[<!ENTITY x>]]><A v=\"&lt;!DOCTYPE x&gt;\"/></R>";
    let doc = Document::parse_strict(benign).unwrap();
    assert_eq!(doc.to_string(), benign);
    assert!(doc.is_well_formed());

    // Without a DTD, an undeclared entity is left verbatim and never resolved.
    let xxe = "<R>&xxe;</R>";
    let doc = Document::parse(xxe).unwrap();
    assert_eq!(
        doc.text_content(doc.root_element().unwrap()).as_deref(),
        Some("&xxe;")
    );
    assert_eq!(doc.to_string(), xxe);
    assert_eq!(kinds(&doc), vec![DiagnosticKind::UnknownEntity]);
    assert!(Document::parse_strict(xxe).is_err());
}

// ---------------------------------------------------------------------------
// Encodings
// ---------------------------------------------------------------------------

#[test]
fn utf8_bom_and_utf16_roundtrip() {
    // UTF-8 with BOM.
    let text = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<Root>ä &amp; ö</Root>";
    let mut bytes = vec![0xEF, 0xBB, 0xBF];
    bytes.extend_from_slice(text.as_bytes());
    let doc = Document::parse_bytes_strict(&bytes).unwrap();
    assert_eq!(doc.encoding(), Encoding::Utf8 { bom: true });
    assert_eq!(
        doc.text_content(doc.root_element().unwrap()).as_deref(),
        Some("ä & ö")
    );
    assert_eq!(doc.to_bytes(), bytes);
    assert_eq!(doc.to_string(), text);

    // UTF-16 in both byte orders, with and without BOM, and both a declared
    // and an undeclared encoding.
    for (little_endian, bom) in [(true, true), (false, true), (true, false), (false, false)] {
        for text in [
            "<?xml version=\"1.0\" encoding=\"UTF-16\"?>\n<Root attr=\"ä\">Grüße &amp; €</Root>\n",
            "<Root attr=\"ä\">Grüße &amp; €</Root>",
        ] {
            let bytes = utf16_bytes(text, little_endian, bom);
            let doc = Document::parse_bytes_strict(&bytes).unwrap();
            let expected = if little_endian {
                Encoding::Utf16Le { bom }
            } else {
                Encoding::Utf16Be { bom }
            };
            assert_eq!(
                doc.encoding(),
                expected,
                "encoding le={little_endian} bom={bom}"
            );
            let root = doc.root_element().unwrap();
            assert_eq!(doc.attr(root, "attr").as_deref(), Some("ä"));
            assert_eq!(
                doc.text_content(root).as_deref(),
                Some("Grüße & €"),
                "content le={little_endian} bom={bom}"
            );
            assert_eq!(
                doc.to_bytes(),
                bytes,
                "roundtrip le={little_endian} bom={bom}"
            );
            assert_eq!(doc.to_string(), text, "text le={little_endian} bom={bom}");
        }
    }

    // UTF-32 BOMs are rejected explicitly rather than mis-decoded.
    assert!(matches!(
        Document::parse_bytes(&[0xFF, 0xFE, 0x00, 0x00]),
        Err(XmlError::Encoding(_))
    ));
}

#[test]
fn legacy_windows1252_files_roundtrip() {
    // Declared Windows-1252.
    let mut bytes = b"<?xml version=\"1.0\" encoding=\"Windows-1252\"?>\n<Root>Pr".to_vec();
    bytes.push(0xFC);
    bytes.extend_from_slice(b"fung ");
    bytes.push(0x80);
    bytes.extend_from_slice(b"</Root>");
    let doc = Document::parse_bytes_strict(&bytes).unwrap();
    assert_eq!(doc.encoding(), Encoding::Windows1252);
    assert_eq!(
        doc.text_content(doc.root_element().unwrap()).as_deref(),
        Some("Prüfung €")
    );
    assert_eq!(doc.to_bytes(), bytes);

    // Declared ISO-8859-1 (decoded with the Windows-1252 superset).
    let mut bytes = b"<?xml version=\"1.0\" encoding=\"ISO-8859-1\"?>\n<Root>caf".to_vec();
    bytes.push(0xE9);
    bytes.extend_from_slice(b"</Root>");
    let doc = Document::parse_bytes_strict(&bytes).unwrap();
    assert_eq!(doc.encoding(), Encoding::Windows1252);
    assert_eq!(
        doc.text_content(doc.root_element().unwrap()).as_deref(),
        Some("café")
    );
    assert_eq!(doc.to_bytes(), bytes);

    // Undeclared Windows-1252 bytes: tolerated (with a diagnostic) but strict
    // parsing rejects the encoding.
    let mut bytes = b"<Root>Pr".to_vec();
    bytes.push(0xFC);
    bytes.extend_from_slice(b"fung</Root>");
    let doc = Document::parse_bytes(&bytes).unwrap();
    assert_eq!(doc.encoding(), Encoding::Windows1252);
    assert_eq!(
        doc.text_content(doc.root_element().unwrap()).as_deref(),
        Some("Prüfung")
    );
    assert_eq!(doc.to_bytes(), bytes);
    assert_eq!(kinds(&doc), vec![DiagnosticKind::EncodingFallback]);
    assert!(matches!(
        Document::parse_bytes_strict(&bytes),
        Err(XmlError::Encoding(_))
    ));

    // Explicit encoding policy.
    let force = ParseOptions::default().with_encoding(EncodingPolicy::Force(Encoding::Windows1252));
    let doc = Document::parse_bytes_with(&bytes, &force).unwrap();
    assert_eq!(
        doc.text_content(doc.root_element().unwrap()).as_deref(),
        Some("Prüfung")
    );
    assert_eq!(doc.to_bytes(), bytes);

    // Editing a legacy-encoded document: representable text is encoded
    // directly, new characters outside Windows-1252 become numeric character
    // references and survive a re-parse.
    let mut doc = Document::parse_bytes(&bytes).unwrap();
    let root = doc.root_element().unwrap();
    doc.set_text_content(root, "Grüße 😀 €").unwrap();
    let output = doc.to_bytes();
    assert!(output.windows(9).any(|window| window == b"&#x1F600;"));
    assert!(output.contains(&0xFC));
    assert!(output.contains(&0x80));
    let reparsed = Document::parse_bytes(&output).unwrap();
    assert_eq!(
        reparsed
            .text_content(reparsed.root_element().unwrap())
            .as_deref(),
        Some("Grüße 😀 €")
    );
}

// ---------------------------------------------------------------------------
// DOM navigation and editing
// ---------------------------------------------------------------------------

const ASSET_TREE: &str = "<AssetList>\n  <Groups>\n    <Group>\n      <Assets>\n        <Asset>\n          <Template>Product</Template>\n          <Values>\n            <Standard>\n              <GUID>42</GUID>\n              <Name>Old</Name>\n            </Standard>\n            <Product><BasePrice>10</BasePrice></Product>\n          </Values>\n        </Asset>\n      </Assets>\n    </Group>\n  </Groups>\n</AssetList>";

#[test]
fn navigation_queries() {
    let doc = Document::parse(ASSET_TREE).unwrap();
    let root = doc.root_element().unwrap();
    assert_eq!(
        doc.root(),
        modtool_core::asset_xml::parse("<x/>").unwrap().root()
    );
    assert_eq!(doc.name(root), Some("AssetList"));
    assert_eq!(doc.root_elements().count(), 1);
    assert_eq!(doc.child_elements(root).count(), 1);
    assert_eq!(
        doc.child(root, "Groups")
            .and_then(|groups| doc.child(groups, "Group"))
            .and_then(|group| doc.child(group, "Assets"))
            .and_then(|assets| doc.child(assets, "Asset"))
            .map(|asset| doc.child_text(asset, "Template").unwrap().into_owned()),
        Some("Product".to_owned())
    );

    let assets = doc
        .child(doc.child(root, "Groups").unwrap(), "Group")
        .unwrap();
    let assets = doc.child(assets, "Assets").unwrap();
    assert_eq!(doc.children_named(assets, "Asset").count(), 1);
    assert_eq!(doc.children_named(assets, "Missing").count(), 0);
    assert_eq!(doc.descendants_named(doc.root(), "Asset").count(), 1);
    assert_eq!(doc.descendants_named(doc.root(), "Missing").count(), 0);

    let asset = doc.descendants_named(doc.root(), "Asset").next().unwrap();
    assert_eq!(
        doc.child_text(asset, "Template").as_deref(),
        Some("Product")
    );
    assert_eq!(
        doc.path_text(asset, &["Values", "Product", "BasePrice"])
            .as_deref(),
        Some("10")
    );
    let standard = doc.find_path(asset, &["Values", "Standard"]).unwrap();
    let guid = doc.find_path(standard, &["GUID"]).unwrap();
    assert_eq!(doc.text_content(guid).as_deref(), Some("42"));
    assert_eq!(doc.find_path(asset, &["Values", "Nope"]), None);
    assert_eq!(doc.find_path(asset, &[]), Some(asset));
    assert_eq!(
        doc.find_path(asset, &["Template"]),
        Some(doc.child(asset, "Template").unwrap())
    );

    // Parent / sibling / ancestor links include the whitespace text nodes.
    assert_eq!(doc.parent(guid), Some(standard));
    assert_eq!(doc.ancestors(guid).last(), Some(doc.root()));
    let first = doc.first_child(asset).unwrap();
    assert_eq!(doc.node_kind(first), Some(NodeKind::Text));
    assert_eq!(doc.prev_sibling(first), None);
    assert_eq!(
        doc.last_child(asset).map(|node| doc.node_kind(node)),
        Some(Some(NodeKind::Text))
    );
    let child_element_names: Vec<&str> = doc
        .child_elements(asset)
        .filter_map(|node| doc.name(node))
        .collect();
    assert_eq!(child_element_names, vec!["Template", "Values"]);
    let values = doc.child(asset, "Values").unwrap();
    assert_eq!(doc.parent(values), Some(asset));
    assert!(
        doc.next_sibling(doc.child(asset, "Template").unwrap())
            .is_some()
    );
    assert_eq!(
        doc.children(asset)
            .filter(|&n| doc.node_kind(n) == Some(NodeKind::Element))
            .count(),
        2
    );
    // The leaf holds one text node ("42").
    assert_eq!(doc.descendants(guid).count(), 1);
    assert_eq!(
        doc.node_kind(doc.first_child(guid).unwrap()),
        Some(NodeKind::Text)
    );

    // text_content of an element concatenates descendant text and CDATA.
    let standard_text = doc.text_content(standard).unwrap();
    assert!(standard_text.contains("42"));
    assert!(standard_text.contains("Old"));
    // The document node also exposes concatenated text content.
    assert!(doc.text_content(doc.root()).is_some());
}

#[test]
fn attribute_edits_canonicalize_only_the_edited_element() {
    let xml = "<ModOps>\n  <ModOp GUID='7' Type=\"add\" Path = \"/Values/Standard\"/>\n  <Other x='1'/>\n</ModOps>";
    let mut doc = Document::parse(xml).unwrap();
    let root = doc.root_element().unwrap();
    let modop = doc.child(root, "ModOp").unwrap();
    assert_eq!(doc.attrs(modop).len(), 3);
    assert_eq!(doc.attr(modop, "GUID").as_deref(), Some("7"));
    assert_eq!(doc.attr(modop, "Path").as_deref(), Some("/Values/Standard"));

    assert_eq!(
        doc.set_attr(modop, "GUID", "8 & 9").unwrap().as_deref(),
        Some("7")
    );
    assert_eq!(doc.attr(modop, "GUID").as_deref(), Some("8 & 9"));
    assert_eq!(
        doc.to_string(),
        "<ModOps>\n  <ModOp GUID=\"8 &amp; 9\" Type=\"add\" Path=\"/Values/Standard\"/>\n  <Other x='1'/>\n</ModOps>"
    );

    assert_eq!(
        doc.remove_attr(modop, "Type").unwrap().as_deref(),
        Some("add")
    );
    assert_eq!(doc.remove_attr(modop, "Type").unwrap(), None);
    assert_eq!(
        doc.to_string(),
        "<ModOps>\n  <ModOp GUID=\"8 &amp; 9\" Path=\"/Values/Standard\"/>\n  <Other x='1'/>\n</ModOps>"
    );

    // New attributes are appended; quoting/escaping round-trips through a
    // re-parse.
    doc.set_attr(modop, "Type", "add \"quoted\" & <tag>")
        .unwrap();
    let reparse = Document::parse(&doc.to_string()).unwrap();
    let reparsed_modop = reparse
        .child(reparse.root_element().unwrap(), "ModOp")
        .unwrap();
    assert_eq!(
        reparse.attr(reparsed_modop, "Type").as_deref(),
        Some("add \"quoted\" & <tag>")
    );
    assert_eq!(
        reparse.attr(reparsed_modop, "GUID").as_deref(),
        Some("8 & 9")
    );
    // The sibling that was not edited kept its original single-quoted spelling.
    assert!(doc.to_string().contains("<Other x='1'/>"));

    assert!(matches!(
        doc.set_attr(modop, "bad name", "x"),
        Err(XmlError::InvalidName(_))
    ));
}

#[test]
fn text_and_name_edits_leave_other_nodes_untouched() {
    let xml = "<Root>\n  <!-- keep me -->\n  <A x='1' y = \"2\">old</A>\n  <B><![CDATA[raw < &]]></B>\n</Root>";
    let mut doc = Document::parse(xml).unwrap();
    let root = doc.root_element().unwrap();
    let a = doc.child(root, "A").unwrap();
    doc.set_text_content(a, "new & <better>").unwrap();
    assert_eq!(
        doc.to_string(),
        "<Root>\n  <!-- keep me -->\n  <A x='1' y = \"2\">new &amp; &lt;better&gt;</A>\n  <B><![CDATA[raw < &]]></B>\n</Root>"
    );
    // Setting the same value again is idempotent.
    let once = doc.to_string();
    doc.set_text_content(a, "new & <better>").unwrap();
    assert_eq!(doc.to_string(), once);
    // CDATA nodes can be edited directly without escaping.
    let b = doc.child(root, "B").unwrap();
    let cdata = doc.first_child(b).unwrap();
    doc.set_text_content(cdata, "a ]]> b").unwrap();
    assert_eq!(
        doc.to_string(),
        "<Root>\n  <!-- keep me -->\n  <A x='1' y = \"2\">new &amp; &lt;better&gt;</A>\n  <B><![CDATA[a ]]]]><![CDATA[> b]]></B>\n</Root>"
    );
    let reparsed = Document::parse(&doc.to_string()).unwrap();
    assert_eq!(
        reparsed
            .text_content(
                reparsed
                    .child(reparsed.root_element().unwrap(), "B")
                    .unwrap()
            )
            .as_deref(),
        Some("a ]]> b")
    );

    // Renaming canonicalizes that element only.
    let mut doc = Document::parse("<R><Old a='1'>text</Old><Keep a='1'/></R>").unwrap();
    let root = doc.root_element().unwrap();
    let old = doc.child(root, "Old").unwrap();
    doc.set_element_name(old, "New").unwrap();
    assert_eq!(
        doc.to_string(),
        "<R><New a=\"1\">text</New><Keep a='1'/></R>"
    );
    assert_eq!(doc.name(old), Some("New"));
    assert!(matches!(
        doc.set_element_name(old, "bad name"),
        Err(XmlError::InvalidName(_))
    ));
    assert!(matches!(
        doc.set_element_name(root, "1bad"),
        Err(XmlError::InvalidName(_))
    ));
}

#[test]
fn structural_edits() {
    let mut doc = Document::parse("<Root><A id=\"1\">one</A><B id=\"2\">two</B></Root>").unwrap();
    let root = doc.root_element().unwrap();
    let a = doc.child(root, "A").unwrap();
    let b = doc.child(root, "B").unwrap();

    // Build a detached element with attribute and text, then place it.
    let c = doc.new_element("C").unwrap();
    doc.set_attr(c, "id", "3").unwrap();
    doc.append_text(c, "three").unwrap();
    assert_eq!(doc.parent(c), None);
    doc.insert_before(root, b, c).unwrap();
    assert_eq!(
        doc.to_string(),
        "<Root><A id=\"1\">one</A><C id=\"3\">three</C><B id=\"2\">two</B></Root>"
    );

    let d = doc.new_element("D").unwrap();
    doc.insert_after(root, a, d).unwrap();
    assert_eq!(
        doc.to_string(),
        "<Root><A id=\"1\">one</A><D></D><C id=\"3\">three</C><B id=\"2\">two</B></Root>"
    );

    let comment = doc.new_comment("head").unwrap();
    doc.prepend_child(root, comment).unwrap();
    assert_eq!(
        doc.to_string(),
        "<Root><!--head--><A id=\"1\">one</A><D></D><C id=\"3\">three</C><B id=\"2\">two</B></Root>"
    );

    // Moving a node already in the tree: remove then re-append at the end.
    doc.remove(c).unwrap();
    assert_eq!(doc.parent(c), None);
    assert_eq!(doc.next_sibling(a), Some(d));
    doc.append_child(root, c).unwrap();
    assert_eq!(doc.parent(c), Some(root));
    assert_eq!(doc.next_sibling(b), Some(c));
    assert_eq!(
        doc.to_string(),
        "<Root><!--head--><A id=\"1\">one</A><D></D><B id=\"2\">two</B><C id=\"3\">three</C></Root>"
    );

    // Moving c between A and D keeps the subtree intact.
    doc.insert_after(root, a, c).unwrap();
    assert_eq!(
        doc.to_string(),
        "<Root><!--head--><A id=\"1\">one</A><C id=\"3\">three</C><D></D><B id=\"2\">two</B></Root>"
    );

    // Remove all children of an explicit element: the empty pair stays.
    let d_node = doc.child(root, "D").unwrap();
    let text = doc.new_text("d");
    doc.append_child(d_node, text).unwrap();
    let empty = doc.new_element("E").unwrap();
    doc.append_child(d_node, empty).unwrap();
    doc.set_text_content(d_node, "").unwrap();
    assert_eq!(
        doc.to_string(),
        "<Root><!--head--><A id=\"1\">one</A><C id=\"3\">three</C><D></D><B id=\"2\">two</B></Root>"
    );

    // Invalid operations.
    assert!(matches!(
        doc.append_child(text, a),
        Err(XmlError::InvalidOperation(_))
    ));
    assert!(matches!(
        doc.append_child(d_node, doc.root()),
        Err(XmlError::InvalidOperation(_))
    ));
    assert!(matches!(
        doc.remove(doc.root()),
        Err(XmlError::InvalidOperation(_))
    ));
    let detached = doc.new_element("X").unwrap();
    assert!(matches!(
        doc.insert_before(root, detached, d),
        Err(XmlError::InvalidOperation(_))
    ));
    assert!(matches!(
        doc.set_text_content(comment, "x"),
        Err(XmlError::InvalidOperation(_))
    ));
    assert!(matches!(
        doc.new_comment("a--b"),
        Err(XmlError::InvalidOperation(_))
    ));
    assert!(matches!(
        doc.new_comment("ends-"),
        Err(XmlError::InvalidOperation(_))
    ));
    assert!(matches!(
        doc.new_element("bad name"),
        Err(XmlError::InvalidName(_))
    ));

    // The result re-parses cleanly.
    let reparsed = Document::parse_strict(&doc.to_string()).unwrap();
    assert_eq!(reparsed.to_string(), doc.to_string());
}

#[test]
fn self_closing_and_implicit_elements_are_repaired_when_edited() {
    // Appending text to a self-closing element expands it.
    let mut doc = Document::parse("<Root><Locked/></Root>").unwrap();
    let root = doc.root_element().unwrap();
    let locked = doc.child(root, "Locked").unwrap();
    doc.append_text(locked, "yes").unwrap();
    assert_eq!(doc.to_string(), "<Root><Locked>yes</Locked></Root>");
    assert_eq!(doc.text_content(locked).as_deref(), Some("yes"));

    // Appending a child to an implicitly closed element gives it a close tag.
    let mut doc = Document::parse("<Root><A>").unwrap();
    assert_eq!(kinds(&doc).len(), 2);
    let root = doc.root_element().unwrap();
    let a = doc.child(root, "A").unwrap();
    let b = doc.new_element("B").unwrap();
    doc.append_child(a, b).unwrap();
    // The unclosed ancestor Root keeps its recovered (unclosed) form; A gains
    // an explicit close tag so its new child is well-formed.
    assert_eq!(doc.to_string(), "<Root><A><B></B></A>");

    // Appending to an element that used Anno's `</>` keeps `</>`.
    let mut doc = Document::parse("<Root><A></></Root>").unwrap();
    let root = doc.root_element().unwrap();
    let a = doc.child(root, "A").unwrap();
    let b = doc.new_element("B").unwrap();
    doc.append_child(a, b).unwrap();
    assert_eq!(doc.to_string(), "<Root><A><B></B></></Root>");

    // Setting an attribute on an implicitly closed element repairs its close.
    let mut doc = Document::parse("<Root><A>").unwrap();
    let root = doc.root_element().unwrap();
    let a = doc.child(root, "A").unwrap();
    doc.set_attr(a, "x", "1").unwrap();
    assert_eq!(doc.to_string(), "<Root><A x=\"1\"></A>");
}

#[test]
fn clone_subtree_is_independent_and_reattachable() {
    let mut doc = Document::parse(
        "<Root><Group><GUID>1</GUID><Name>Old</Name><Items><Item>a</Item></Items></Group></Root>",
    )
    .unwrap();
    let root = doc.root_element().unwrap();
    let group = doc.child(root, "Group").unwrap();
    let clone = doc.clone_subtree(group).unwrap();
    assert_eq!(doc.parent(clone), None);
    let clone_guid = doc.find_path(clone, &["GUID"]).unwrap();
    doc.set_text_content(clone_guid, "2").unwrap();
    let clone_name = doc.find_path(clone, &["Name"]).unwrap();
    doc.set_text_content(clone_name, "New").unwrap();
    doc.insert_after(root, group, clone).unwrap();

    assert_eq!(
        doc.to_string(),
        "<Root><Group><GUID>1</GUID><Name>Old</Name><Items><Item>a</Item></Items></Group><Group><GUID>2</GUID><Name>New</Name><Items><Item>a</Item></Items></Group></Root>"
    );
    // The original subtree is unchanged.
    assert_eq!(doc.path_text(group, &["GUID"]).as_deref(), Some("1"));
    assert_eq!(doc.path_text(group, &["Name"]).as_deref(), Some("Old"));
    assert_eq!(doc.path_text(clone, &["GUID"]).as_deref(), Some("2"));
    assert_eq!(doc.children_named(root, "Group").count(), 2);

    // Deep clones of subtrees that contain recovered raw nodes work too.
    let mut fragment = Document::parse("<R><A><B/></A><Raw>@x</Raw></R>").unwrap();
    let root = fragment.root_element().unwrap();
    let raw = fragment.child(root, "Raw").unwrap();
    let raw_clone = fragment.clone_subtree(raw).unwrap();
    fragment.append_child(root, raw_clone).unwrap();
    assert_eq!(
        fragment.to_string(),
        "<R><A><B/></A><Raw>@x</Raw><Raw>@x</Raw></R>"
    );

    // Cycles are rejected.
    let mut doc = Document::parse("<Root><A><B/></A></Root>").unwrap();
    let root = doc.root_element().unwrap();
    let a = doc.child(root, "A").unwrap();
    let b = doc.child(a, "B").unwrap();
    assert!(matches!(
        doc.append_child(b, a),
        Err(XmlError::InvalidOperation(_))
    ));
    assert!(matches!(
        doc.append_child(b, root),
        Err(XmlError::InvalidOperation(_))
    ));
    assert!(matches!(
        doc.insert_after(b, b, a),
        Err(XmlError::InvalidOperation(_))
    ));
    assert!(matches!(
        doc.clone_subtree(doc.root()),
        Err(XmlError::InvalidOperation(_))
    ));
    // Moving a node to its current position is a harmless no-op.
    assert!(doc.append_child(a, b).is_ok());
}

// ---------------------------------------------------------------------------
// Edge cases and adversarial inputs
// ---------------------------------------------------------------------------

#[test]
fn namespaces_and_unicode_names() {
    let xml = "<p:Root xmlns:p=\"urn:x\" p:attr=\"v\"><p:Child>t</p:Child></p:Root>";
    let mut doc = Document::parse_strict(xml).unwrap();
    let root = doc.root_element().unwrap();
    assert_eq!(doc.name(root), Some("p:Root"));
    assert_eq!(doc.attr(root, "xmlns:p").as_deref(), Some("urn:x"));
    assert_eq!(doc.attr(root, "p:attr").as_deref(), Some("v"));
    assert_eq!(doc.child_text(root, "p:Child").as_deref(), Some("t"));
    assert_eq!(doc.to_string(), xml);
    doc.set_attr(root, "p:attr", "w").unwrap();
    assert_eq!(
        doc.to_string(),
        "<p:Root xmlns:p=\"urn:x\" p:attr=\"w\"><p:Child>t</p:Child></p:Root>"
    );

    let unicode = "<Wurzel><Übung>ä</Übung></Wurzel>";
    let doc = Document::parse_strict(unicode).unwrap();
    assert_eq!(doc.to_string(), unicode);
    assert_eq!(
        doc.child_text(doc.root_element().unwrap(), "Übung")
            .as_deref(),
        Some("ä")
    );
}

#[test]
fn malformed_markup_is_recovered_and_preserved() {
    // Invalid XML name: tolerated (with a diagnostic) and byte-preserved.
    let doc = Document::parse("<1a>x</1a>").unwrap();
    assert_eq!(doc.to_string(), "<1a>x</1a>");
    assert_eq!(kinds(&doc), vec![DiagnosticKind::InvalidName]);
    assert!(Document::parse_strict("<1a>x</1a>").is_err());

    // A bare `<` in text: the bogus "tag" is kept as raw markup; the closing
    // `</a>` it swallowed is part of those preserved bytes.
    let bare = "<a>text < more</a>";
    let doc = Document::parse(bare).unwrap();
    assert_eq!(doc.to_string(), bare);
    assert_eq!(
        kinds(&doc),
        vec![
            DiagnosticKind::MalformedMarkup,
            DiagnosticKind::UnclosedElement
        ]
    );
    assert_eq!(doc.stats().raw_markup_nodes, 1);
    assert!(Document::parse_strict(bare).is_err());

    // Truncated markup at EOF: unparsed remainder preserved.
    let truncated = "<a><b";
    let doc = Document::parse(truncated).unwrap();
    assert_eq!(doc.to_string(), truncated);
    assert_eq!(
        kinds(&doc),
        vec![
            DiagnosticKind::UnparsedRemainder,
            DiagnosticKind::UnclosedElement
        ]
    );
    assert_eq!(doc.stats().elements, 1);
    assert!(Document::parse_strict(truncated).is_err());

    // Unclosed comment / CDATA / attribute values are preserved verbatim.
    for input in [
        "<!-- unclosed",
        "<a><![CDATA[unclosed",
        "<a attr=\"unterminated>",
    ] {
        let doc = Document::parse(input).unwrap();
        assert_eq!(doc.to_string(), input, "roundtrip {input:?}");
        assert!(Document::parse_strict(input).is_err());
    }

    // `--` inside a comment is a strict error but is preserved in tolerant mode.
    let bad_comment = "<R><!-- a -- b --></R>";
    let doc = Document::parse(bad_comment).unwrap();
    assert_eq!(doc.to_string(), bad_comment);
    assert_eq!(kinds(&doc), vec![DiagnosticKind::MalformedComment]);
    assert!(Document::parse_strict(bad_comment).is_err());

    // Malformed attribute syntax keeps the raw start tag.
    let bad_attr = "<a x=1 y=\"2\" z/></a>";
    let doc = Document::parse(bad_attr).unwrap();
    assert_eq!(doc.to_string(), bad_attr);
    assert!(kinds(&doc).contains(&DiagnosticKind::InvalidAttribute));
    assert!(Document::parse_strict(bad_attr).is_err());
    // The attributes that could be parsed are still available.
    let root = doc.root_element().unwrap();
    assert_eq!(doc.attr(root, "y").as_deref(), Some("2"));
}

#[test]
fn limits_are_enforced() {
    let deep = format!("{}{}", "<a>".repeat(30), "</a>".repeat(30));
    let options = ParseOptions::default().with_limits(ParseLimits {
        max_depth: 10,
        ..ParseLimits::default()
    });
    assert!(matches!(
        Document::parse_with(&deep, &options),
        Err(XmlError::LimitExceeded {
            what: "element depth",
            limit: 10,
            ..
        })
    ));
    let default = Document::parse(&deep).unwrap();
    assert_eq!(default.stats().max_depth, 30);
    assert_eq!(default.to_string(), deep);

    let wide = "<R><A/><B/><C/><D/><E/></R>";
    let options = ParseOptions::default().with_limits(ParseLimits {
        max_nodes: 5,
        ..ParseLimits::default()
    });
    assert!(matches!(
        Document::parse_with(wide, &options),
        Err(XmlError::LimitExceeded {
            what: "node",
            limit: 5,
            ..
        })
    ));

    let attrs = "<R a=\"1\" b=\"2\" c=\"3\"/>";
    let options = ParseOptions::default().with_limits(ParseLimits {
        max_attributes: 2,
        ..ParseLimits::default()
    });
    assert!(matches!(
        Document::parse_with(attrs, &options),
        Err(XmlError::LimitExceeded {
            what: "attributes per element",
            limit: 2,
            ..
        })
    ));
    assert!(Document::parse(attrs).is_ok());

    // A forced encoding can still be requested on edge inputs.
    let options =
        ParseOptions::default().with_encoding(EncodingPolicy::Force(Encoding::Utf8 { bom: false }));
    assert!(Document::parse_with("<R/>", &options).is_ok());
}

#[test]
fn parser_never_panics_on_adversarial_inputs() {
    let inputs = [
        "<",
        ">",
        "</",
        "</>",
        "<a",
        "<a ",
        "<a x=",
        "<a x='",
        "<a/ >",
        "< a>",
        "<a x=1/>",
        "<a x='1' x='2'/>",
        "<a x='1'/>",
        "<a x=\"1\"/>",
        "<a>text < more</a>",
        "<a><b></a></b>",
        "<a></b></a>",
        "<a><b></a>",
        "<0/>",
        "<a>&#0;</a>",
        "<a>&#xFFFFFFFF;</a>",
        "<a>&;&amp;&#x41;&#65;</a>",
        "<a a=\"&amp;\"/>",
        "<a a=\"&bogus;\"/>",
        "<a>😀</a>",
        "<a>\u{0}</a>",
        "<a>\u{1}</a>",
        "<a></a >",
        "<a></ >",
        "<a/></ >",
        "<?xml",
        "<?xml version=\"1.0\"?>",
        "<?xml version=\"1.0\"?><a/>",
        "<?xml version=\"1.0\"?><?xml version=\"1.0\"?><a/>",
        "<!-- unclosed",
        "<!-- -- -->",
        "<!---->",
        "<a><!-- unterminated",
        "<a><![CDATA[unterminated",
        "<a><![CDATA[]]]]></a>",
        "<!foo><a/>",
        "<!>",
        "<a><!foo></a>",
        "<a><![CDATA[<!DOCTYPE x>]]></a>",
        "<a><!-- <!DOCTYPE x> --></a>",
        "<!DOCTYPE x",
        "<a><!DOCTYPE x></a>",
        "<!ENTITY x \"y\">",
        "<a><b <!DOCTYPE x>",
        "<a><b <!ENTITY x>",
        "<?pi?>",
        "<?pi data?>",
        "<?xml-stylesheet href=\"x\"?>",
        "<a/><b/>",
        "<a/><b/><c/>",
        "text<a/>text",
        "<a>\r\n</a>",
    ];
    for input in inputs {
        let doc = match Document::parse(input) {
            Ok(doc) => doc,
            Err(err) => {
                assert!(
                    matches!(err, XmlError::DtdForbidden { .. }),
                    "unexpected hard error for {input:?}: {err}"
                );
                continue;
            }
        };
        // Tolerant parsing preserves the exact input...
        let rendered = doc.to_string();
        assert_eq!(rendered, input, "tolerant roundtrip failed for {input:?}");
        assert_eq!(doc.to_bytes(), input.as_bytes());
        // ...and re-parsing the output is stable.
        let again = Document::parse(&rendered).unwrap();
        assert_eq!(
            again.to_string(),
            rendered,
            "re-parse not stable for {input:?}"
        );
        // Every node kind must be reachable through the navigation API.
        for node in doc.descendants(doc.root()) {
            let _ = doc.node_kind(node);
            let _ = doc.parent(node);
            let _ = doc.next_sibling(node);
            let _ = doc.prev_sibling(node);
            let _ = doc.name(node);
            let _ = doc.attrs(node);
            let _ = doc.text_content(node);
            let _ = doc.comment(node);
            let _ = doc.raw_markup(node);
            let _ = doc.processing_instruction(node);
        }
        let _ = doc.stats();
        let _ = doc.xml_declaration();
    }
}

// ---------------------------------------------------------------------------
// Bundled corpus
// ---------------------------------------------------------------------------

#[test]
fn bundled_corpus_roundtrips_and_classifies() {
    let workspace = workspace_root();
    let corpus_root = workspace.join("ModTool_5.5");
    if !corpus_root.is_dir() {
        eprintln!(
            "SKIP bundled_corpus_roundtrips_and_classifies: {} is not present",
            corpus_root.display()
        );
        return;
    }

    let mut files = Vec::new();
    collect_files(&corpus_root, "xml", &mut files);
    let editor_files = files
        .iter()
        .filter(|path| relative(&corpus_root, path).starts_with("ModTool/EditorFiles/"))
        .count();

    let mut strict_ok = 0usize;
    let mut strict_err = 0usize;
    let mut tolerant_ok = 0usize;
    let mut roundtrip_ok = 0usize;
    let mut diag_counts: BTreeMap<&'static str, usize> = BTreeMap::new();
    let mut encoding_counts: BTreeMap<&'static str, usize> = BTreeMap::new();
    let mut failures: Vec<String> = Vec::new();
    let mut files_with_diags = 0usize;

    for path in &files {
        let rel = relative(&corpus_root, path);
        let bytes = fs::read(path).unwrap_or_else(|e| panic!("cannot read {rel}: {e}"));
        let doc = match Document::parse_bytes(&bytes) {
            Ok(doc) => doc,
            Err(error) => {
                failures.push(format!("{rel}: tolerant parse failed: {error}"));
                continue;
            }
        };
        tolerant_ok += 1;
        // Never write to the corpus; only compare in memory.
        let rendered = doc.to_bytes();
        if rendered == bytes {
            roundtrip_ok += 1;
        } else {
            failures.push(format!(
                "{rel}: roundtrip differs ({} in, {} out)",
                bytes.len(),
                rendered.len()
            ));
        }
        let encoding_label = match doc.encoding() {
            Encoding::Utf8 { bom: false } => "utf8",
            Encoding::Utf8 { bom: true } => "utf8-bom",
            Encoding::Utf16Le { .. } => "utf16le",
            Encoding::Utf16Be { .. } => "utf16be",
            Encoding::Windows1252 => "windows-1252",
        };
        *encoding_counts.entry(encoding_label).or_insert(0) += 1;
        if !doc.diagnostics().is_empty() {
            files_with_diags += 1;
        }
        for diagnostic in doc.diagnostics() {
            let label = match diagnostic.kind() {
                DiagnosticKind::EncodingFallback => "EncodingFallback",
                DiagnosticKind::MisplacedDeclaration => "MisplacedDeclaration",
                DiagnosticKind::MalformedMarkup => "MalformedMarkup",
                DiagnosticKind::MalformedComment => "MalformedComment",
                DiagnosticKind::MalformedProcessingInstruction => "MalformedProcessingInstruction",
                DiagnosticKind::InvalidName => "InvalidName",
                DiagnosticKind::InvalidAttribute => "InvalidAttribute",
                DiagnosticKind::UnknownEntity => "UnknownEntity",
                DiagnosticKind::MultipleRootElements => "MultipleRootElements",
                DiagnosticKind::TextOutsideRoot => "TextOutsideRoot",
                DiagnosticKind::StrayEndTag => "StrayEndTag",
                DiagnosticKind::MismatchedEndTag => "MismatchedEndTag",
                DiagnosticKind::UnclosedElement => "UnclosedElement",
                DiagnosticKind::UnparsedRemainder => "UnparsedRemainder",
                DiagnosticKind::MissingRootElement => "MissingRootElement",
            };
            *diag_counts.entry(label).or_insert(0) += 1;
        }
        match Document::parse_bytes_strict(&bytes) {
            Ok(strict_doc) => {
                strict_ok += 1;
                // A clean tolerant parse and a strict parse must agree on the
                // serialized bytes.
                let strict_bytes = strict_doc.to_bytes();
                if strict_bytes != bytes {
                    failures.push(format!("{rel}: strict roundtrip differs"));
                }
                if !doc.is_well_formed() {
                    failures.push(format!(
                        "{rel}: strict accepted a document that tolerant parsing flagged"
                    ));
                }
            }
            Err(_) => strict_err += 1,
        }
    }

    eprintln!(
        "corpus: files={} editor_files={} tolerant_ok={} roundtrip_ok={} strict_ok={} strict_err={} files_with_diags={}",
        files.len(),
        editor_files,
        tolerant_ok,
        roundtrip_ok,
        strict_ok,
        strict_err,
        files_with_diags
    );
    eprintln!("corpus encodings: {encoding_counts:?}");
    eprintln!("corpus diagnostics: {diag_counts:?}");

    assert!(
        failures.is_empty(),
        "corpus failures:\n{}",
        failures.join("\n")
    );
    assert_eq!(files.len(), 739, "unexpected bundled .xml file count");
    assert_eq!(editor_files, 687, "unexpected EditorFiles .xml count");
    assert_eq!(
        tolerant_ok, 739,
        "every bundled XML file should tolerate-parse"
    );
    assert_eq!(
        roundtrip_ok, 739,
        "every bundled XML file should round-trip byte-exactly"
    );
    // Independent baseline: Python ElementTree after cp1252 decoding accepts
    // exactly 516 of the 739 files as well-formed XML. Strict mode must match.
    assert_eq!(strict_ok, 516, "strict-valid file count");
    assert_eq!(strict_err, 223, "strict-rejected file count");
    assert_eq!(
        diag_counts,
        BTreeMap::from([
            ("EncodingFallback", 3),
            ("MissingRootElement", 217),
            ("MultipleRootElements", 2),
            ("StrayEndTag", 5),
            ("TextOutsideRoot", 147),
            ("UnclosedElement", 2),
        ])
    );
    assert_eq!(
        encoding_counts,
        BTreeMap::from([("utf8", 721), ("utf8-bom", 13), ("windows-1252", 5)])
    );
}

#[test]
fn bundled_corpus_spot_checks() {
    let workspace = workspace_root();
    let corpus_root = workspace.join("ModTool_5.5");
    if !corpus_root.is_dir() {
        eprintln!("SKIP bundled_corpus_spot_checks: corpus is not present");
        return;
    }
    let read = |rel: &str| fs::read(corpus_root.join(rel)).expect("fixture exists");

    // FileFormats interpreter: UTF-8 BOM, declaration, comments, attributes and
    // self-closing tags.
    let rel = "ModTool/bin/FileFormats/a7tinfo.xml";
    let bytes = read(rel);
    let doc = Document::parse_bytes(&bytes).unwrap();
    assert_eq!(doc.encoding(), Encoding::Utf8 { bom: true });
    assert!(doc.is_well_formed(), "{:?}", doc.diagnostics());
    assert_eq!(doc.to_bytes(), bytes);
    assert_eq!(
        doc.xml_declaration(),
        Some(" version=\"1.0\" encoding=\"UTF-8\" ")
    );
    assert!(
        doc.source()
            .contains("<Convert Path=\"//MapTemplate/Size\" Type=\"Int32\" Structure=\"List\"/>")
    );
    assert_eq!(
        doc.root_element().and_then(|r| doc.name(r)),
        Some("Converts")
    );
    assert!(doc.stats().comments > 0);

    // Windows-1252 fragment without a declaration (a real `res/xml_police.xml`
    // style file): recovered encoding + German umlaut.
    let rel = "ModTool/res/xml_police.xml";
    let bytes = read(rel);
    let doc = Document::parse_bytes(&bytes).unwrap();
    assert_eq!(doc.encoding(), Encoding::Windows1252);
    assert_eq!(doc.to_bytes(), bytes);
    let root = doc.root_element().unwrap();
    assert_eq!(doc.name(root), Some("IncidentResolver"));
    // "Bürgerwehr" appears in a comment; the source text is decoded correctly
    // from the undeclared Windows-1252 bytes.
    assert!(doc.source().contains("Bürgerwehr"));
    let comment_bodies: Vec<&str> = doc
        .descendants(doc.root())
        .filter_map(|node| doc.comment(node))
        .collect();
    assert!(
        comment_bodies
            .iter()
            .any(|body| body.contains("Bürgerwehr"))
    );
    assert!(matches!(
        Document::parse_bytes_strict(&bytes),
        Err(XmlError::Encoding(_))
    ));

    // Malformed fragment `res/item.xml`: one root plus two stray end tags.
    let rel = "ModTool/res/item.xml";
    let bytes = read(rel);
    let doc = Document::parse_bytes(&bytes).unwrap();
    assert_eq!(doc.to_bytes(), bytes);
    assert_eq!(doc.root_elements().count(), 1);
    assert_eq!(doc.name(doc.root_element().unwrap()), Some("Asset"));
    assert_eq!(doc.stats().stray_end_tags, 2);
    assert!(Document::parse_bytes_strict(&bytes).is_err());

    // Empty placeholder files.
    let rel = "ModTool/EditorFiles/_qFactoryTemplates/000001 [FactoryBuilding7].xml";
    let bytes = read(rel);
    assert!(bytes.is_empty());
    let doc = Document::parse_bytes(&bytes).unwrap();
    assert_eq!(doc.to_bytes(), bytes);
    assert_eq!(doc.stats(), Default::default());
    assert_eq!(kinds(&doc), vec![DiagnosticKind::MissingRootElement]);

    // Trigger "XML" that is actually newline-separated numbers.
    let rel = "ModTool/EditorFiles/_tTriggers/100415.xml";
    let bytes = read(rel);
    let doc = Document::parse_bytes(&bytes).unwrap();
    assert_eq!(doc.to_bytes(), bytes);
    assert_eq!(doc.root_element(), None);
    assert_eq!(
        kinds(&doc),
        vec![
            DiagnosticKind::TextOutsideRoot,
            DiagnosticKind::MissingRootElement
        ]
    );

    // Real EditorFiles asset fragment with a German name and comments: the
    // 4-space-indented document should parse strictly and round-trip.
    let rel = "ModTool/EditorFiles/WorkforceMenu/25000087 [WorkforceMenu].xml";
    let bytes = read(rel);
    let doc = Document::parse_bytes(&bytes).unwrap();
    assert!(doc.is_well_formed(), "{:?}", doc.diagnostics());
    assert_eq!(doc.to_bytes(), bytes);
    assert!(doc.stats().elements > 10);
    let root = doc.root_element().unwrap();
    assert_eq!(doc.name(root), Some("ModOps"));
    assert!(doc.stats().comments > 0);
    let modop = doc.child(root, "ModOp").unwrap();
    assert_eq!(doc.attr(modop, "GUID").as_deref(), Some("25000087"));
    assert_eq!(doc.attr(modop, "Type").as_deref(), Some("replace"));
    assert_eq!(doc.attr(modop, "Path").as_deref(), Some("/"));
    assert_eq!(doc.descendants_named(doc.root(), "Asset").count(), 8);
    let guid_texts: Vec<String> = doc
        .descendants_named(doc.root(), "GUID")
        .filter_map(|node| doc.text_content(node).map(|text| text.into_owned()))
        .collect();
    assert!(
        guid_texts.iter().any(|text| text == "25000087"),
        "guid texts: {guid_texts:?}"
    );
    // Escape sequences inside comments stay untouched (`&lt;br/&gt;`).
    assert!(
        doc.source()
            .contains("Hacienda-&lt;br/&gt;Chilisaucenfabrik")
    );

    // FC dialect note: `trelawny.fc` is plain text (hex-encoded values) and
    // parses like any other document.
    let rel = "ModTool/bin/trelawny.fc";
    let bytes = read(rel);
    let doc = Document::parse_bytes(&bytes).unwrap();
    assert!(doc.is_well_formed(), "{:?}", doc.diagnostics());
    assert_eq!(doc.to_bytes(), bytes);
    assert_eq!(
        doc.root_element().and_then(|r| doc.name(r)),
        Some("MapTemplate")
    );

    // `world_map_01.fc` is the raw-binary FC dialect (85 literal
    // `CDATA[<len><bytes>]` blocks). This layer does not decode those blocks,
    // but it must neither panic nor corrupt the file: tolerant parsing maps the
    // bytes through the bijective Windows-1252 codec and reproduces them
    // exactly.
    let rel = "ModTool/res/Sessions/[Sessions] ModTool/data/graphics/ui/3d_objects/world_map/world_map_01.fc";
    let bytes = read(rel);
    assert_eq!(bytes.len(), 683_800);
    let doc = Document::parse_bytes(&bytes).unwrap();
    assert_eq!(doc.encoding(), Encoding::Windows1252);
    assert_eq!(doc.to_bytes(), bytes);
}

// ---------------------------------------------------------------------------
// Retail assets.xml (90.9 MB)
// ---------------------------------------------------------------------------

fn retail_assets_path(workspace: &Path) -> Option<PathBuf> {
    [
        "target/retail-sample2/data/config/export/main/asset/assets.xml",
        "target/retail-sample/data/config/export/main/asset/assets.xml",
    ]
    .iter()
    .map(|rel| workspace.join(rel))
    .find(|path| path.is_file())
}

#[test]
fn retail_assets_xml_counts_navigation_and_roundtrip() {
    let workspace = workspace_root();
    let Some(path) = retail_assets_path(&workspace) else {
        eprintln!(
            "SKIP retail_assets_xml_counts_navigation_and_roundtrip: retail assets.xml not present"
        );
        return;
    };
    let bytes = fs::read(&path).expect("retail assets.xml readable");
    assert_eq!(bytes.len(), 90_951_631, "unexpected retail assets.xml size");

    let started = std::time::Instant::now();
    let doc = Document::parse_bytes(&bytes).unwrap();
    let parse_time = started.elapsed();

    assert_eq!(doc.encoding(), Encoding::Utf8 { bom: false });
    assert!(
        doc.diagnostics().is_empty(),
        "retail assets.xml should parse cleanly, got {:?}",
        doc.diagnostics().iter().take(5).collect::<Vec<_>>()
    );
    assert!(doc.is_well_formed());

    // Counts independently measured over the raw text with Python regexes:
    // 1,103,423 start tags + 56,306 self-closing tags = 1,159,729 elements and
    // 2,263,151 text chunks (1,684,250 of them indentation whitespace).
    let stats = doc.stats();
    eprintln!("retail stats: {stats:?} (parse {parse_time:?})");
    assert_eq!(stats.elements, 1_159_729);
    assert_eq!(stats.attributes, 0);
    assert_eq!(stats.text_nodes, 2_263_151);
    assert_eq!(stats.cdata_nodes, 0);
    assert_eq!(stats.comments, 0);
    assert_eq!(stats.processing_instructions, 0);
    assert_eq!(stats.declarations, 0);
    assert_eq!(stats.stray_end_tags, 0);
    assert_eq!(stats.raw_markup_nodes, 0);
    assert_eq!(stats.node_count, 3_422_880);
    assert_eq!(stats.max_depth, 45);

    // Navigation over the real asset database.
    let root = doc.root_element().unwrap();
    assert_eq!(doc.name(root), Some("AssetList"));
    assert_eq!(doc.root_elements().count(), 1);
    assert_eq!(doc.descendants_named(doc.root(), "Asset").count(), 51_260);
    assert_eq!(doc.descendants_named(doc.root(), "Group").count(), 9_360);
    assert_eq!(doc.descendants_named(doc.root(), "Assets").count(), 7_442);
    assert_eq!(
        doc.descendants_named(doc.root(), "Template").count(),
        58_562
    );
    assert_eq!(doc.descendants_named(doc.root(), "GUID").count(), 53_834);

    // Known first asset: the OnlineText text asset (GUID 999272).
    let first_asset = doc.descendants_named(doc.root(), "Asset").next().unwrap();
    assert_eq!(
        doc.child_text(first_asset, "Template").as_deref(),
        Some("Text")
    );
    assert_eq!(
        doc.path_text(first_asset, &["Values", "Standard", "GUID"])
            .as_deref(),
        Some("999272")
    );
    assert_eq!(
        doc.path_text(first_asset, &["Values", "Standard", "Name"])
            .as_deref(),
        Some("OnlineText")
    );
    assert_eq!(
        doc.path_text(
            first_asset,
            &["Values", "Text", "LocaText", "English", "Text"]
        )
        .as_deref(),
        Some("OnlineText")
    );
    // Text content of an element containing child elements is the concatenation
    // of descendant text (the asset has indentation, so just check it contains
    // the known values and has no entity artefacts).
    let asset_text = doc.text_content(first_asset).unwrap();
    assert!(asset_text.contains("OnlineText"));
    assert!(!asset_text.contains("&amp;"));

    // Entity decoding: the raw source uses `&lt;br/&gt;` and `&amp;`; decoded
    // text must contain `<br/>` and `&` while the source keeps the raw forms.
    assert!(doc.source().contains("&lt;br/&gt;"));
    let mut found_decoded_break = false;
    let mut found_decoded_amp = false;
    for node in doc.descendants(doc.root()) {
        if doc.node_kind(node) == Some(NodeKind::Text) {
            let text = doc.text_content(node).unwrap();
            if text.contains("<br/>") {
                found_decoded_break = true;
            }
            if text.contains(" & ") {
                found_decoded_amp = true;
            }
            if found_decoded_break && found_decoded_amp {
                break;
            }
        }
    }
    assert!(found_decoded_break, "expected decoded &lt;br/&gt; text");
    assert!(found_decoded_amp, "expected decoded &amp; text");

    // Byte-exact serialization of the complete 90.9 MB file.
    let serialize_started = std::time::Instant::now();
    let rendered = doc.to_bytes();
    let serialize_time = serialize_started.elapsed();
    assert_eq!(rendered.len(), bytes.len());
    assert!(
        rendered == bytes,
        "retail assets.xml must round-trip byte-exactly"
    );
    assert_eq!(doc.to_string(), doc.source());
    eprintln!(
        "retail roundtrip ok (serialize {serialize_time:?}, parse+check total {:?})",
        started.elapsed()
    );

    // Editing a copy of one real asset: change a leaf, append a cloned asset to
    // its Assets container, and serialize again. Synthetic tests cover the DOM
    // details; this proves the same operations work on the real document.
    let mut doc = doc;
    let target = doc.descendants_named(doc.root(), "Asset").nth(100).unwrap();
    let guid_node = doc
        .find_path(target, &["Values", "Standard", "GUID"])
        .unwrap();
    let old_guid = doc.text_content(guid_node).unwrap().into_owned();
    doc.set_text_content(guid_node, "424242").unwrap();
    assert_eq!(
        doc.path_text(target, &["Values", "Standard", "GUID"])
            .as_deref(),
        Some("424242")
    );
    let assets_container = doc.parent(target).unwrap();
    assert_eq!(doc.name(assets_container), Some("Assets"));
    let clone = doc.clone_subtree(target).unwrap();
    let clone_guid = doc
        .find_path(clone, &["Values", "Standard", "GUID"])
        .unwrap();
    doc.set_text_content(clone_guid, "424243").unwrap();
    doc.insert_after(assets_container, target, clone).unwrap();
    assert_eq!(doc.descendants_named(doc.root(), "Asset").count(), 51_261);
    let edited = doc.to_bytes();
    assert_ne!(edited, bytes);
    assert_ne!(old_guid, "424242");
    // The edit is local: bytes before the target GUID (which belongs to the
    // 101st asset) are unchanged, and the edited GUID starts at that offset.
    let diff_position = bytes
        .iter()
        .zip(edited.iter())
        .position(|(original, changed)| original != changed)
        .expect("edit changed the output");
    let guid_start = bytes[..diff_position]
        .windows(b"<GUID>".len())
        .rposition(|window| window == b"<GUID>")
        .expect("diff lies inside the edited GUID")
        + b"<GUID>".len();
    assert_eq!(
        &bytes[guid_start..guid_start + old_guid.len()],
        old_guid.as_bytes()
    );
    assert!(edited[..guid_start] == bytes[..guid_start]);
    assert!(edited[guid_start..].starts_with(b"424242"));
    assert!(
        edited
            .windows(21)
            .any(|window| window == b"<GUID>424242</GUID>\r\n")
    );
    assert!(
        edited
            .windows(21)
            .any(|window| window == b"<GUID>424243</GUID>\r\n")
    );
    // A full re-parse of the edited 90 MB document still works.
    let reparsed = Document::parse_bytes(&edited).unwrap();
    assert!(reparsed.diagnostics().is_empty());
    assert_eq!(
        reparsed.descendants_named(reparsed.root(), "Asset").count(),
        51_261
    );
}

#[test]
fn encode_text_uses_the_documents_encoding_and_bom_is_not_in_source() {
    let text = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<Root>ä ö €</Root>";
    let utf8 = text.as_bytes().to_vec();
    let mut utf8_bom = vec![0xEF, 0xBB, 0xBF];
    utf8_bom.extend_from_slice(text.as_bytes());
    for (bytes, encoding) in [
        (utf8, Encoding::Utf8 { bom: false }),
        (utf8_bom, Encoding::Utf8 { bom: true }),
    ] {
        let doc = Document::parse_bytes(&bytes).unwrap();
        assert_eq!(doc.encoding(), encoding);
        assert!(
            !doc.source().starts_with('\u{feff}'),
            "BOM is bytes, not source text"
        );
        assert_eq!(doc.source(), text);
        assert_eq!(doc.encode_text(doc.source()), bytes);
        let edited = doc.source().replace("ä", "ü");
        let encoded = doc.encode_text(&edited);
        let mut expected_text = edited.as_bytes().to_vec();
        if matches!(encoding, Encoding::Utf8 { bom: true }) {
            expected_text.splice(0..0, [0xEF, 0xBB, 0xBF]);
        }
        assert_eq!(encoded, expected_text);
        assert_eq!(Document::parse_bytes(&encoded).unwrap().source(), edited);
    }
    for (little_endian, bom) in [(true, true), (false, true), (true, false), (false, false)] {
        let bytes = utf16_bytes(text, little_endian, bom);
        let doc = Document::parse_bytes(&bytes).unwrap();
        let encoding = if little_endian {
            Encoding::Utf16Le { bom }
        } else {
            Encoding::Utf16Be { bom }
        };
        assert_eq!(doc.encoding(), encoding);
        assert!(!doc.source().starts_with('\u{feff}'));
        assert_eq!(doc.source(), text);
        assert_eq!(doc.encode_text(doc.source()), bytes);
        assert_eq!(doc.to_bytes(), bytes);
    }
}

#[test]
fn encode_text_round_trips_every_windows1252_high_byte() {
    let mut bytes = b"<Root><!--".to_vec();
    bytes.extend(0x80u8..=0xFF);
    bytes.extend_from_slice(b"--></Root>");
    let doc = Document::parse_bytes(&bytes).unwrap();
    assert_eq!(doc.encoding(), Encoding::Windows1252);
    assert_eq!(doc.encode_text(doc.source()), bytes);
    assert_eq!(doc.to_bytes(), bytes);
    assert_eq!(
        doc.encode_text("Grüße € Ÿ ö ÿ"),
        vec![
            b'G', b'r', 0xFC, 0xDF, b'e', b' ', 0x80, b' ', 0x9F, b' ', 0xF6, b' ', 0xFF
        ]
    );
}

#[test]
fn element_source_span_covers_start_and_close_tags() {
    let text = "<Root><A /><B>one<B>two</B></B><C></C><D></></Root>";
    let doc = Document::parse(text).unwrap();
    let root = doc.root_element().unwrap();
    let slice = |id| doc.element_source_span(id).map(|range| &text[range]);
    assert_eq!(slice(root), Some(text));
    assert_eq!(doc.element_source_span(doc.root()), None);
    let a = doc.children_named(root, "A").next().unwrap();
    assert_eq!(slice(a), Some("<A />"));
    let b = doc.children_named(root, "B").next().unwrap();
    assert_eq!(slice(b), Some("<B>one<B>two</B></B>"));
    let inner_b = doc.children_named(b, "B").next().unwrap();
    assert_eq!(slice(inner_b), Some("<B>two</B>"));
    let c = doc.children_named(root, "C").next().unwrap();
    assert_eq!(slice(c), Some("<C></C>"));
    let d = doc.children_named(root, "D").next().unwrap();
    assert_eq!(
        slice(d),
        None,
        "Anno-empty close tag has no stored close span"
    );
}

#[test]
fn attr_value_source_span_walks_only_the_start_tag() {
    let text = "<Root guid='lower' Note=\"<ModOp GUID='fake'> > <\" GUID = \"10,11\" Path='A>B<ModOp' Empty=\"\" Tail=\"z\" />";
    let doc = Document::parse(text).unwrap();
    let root = doc.root_element().unwrap();
    let slice = |name: &str| {
        doc.attr_value_source_span(root, name)
            .map(|range| &text[range])
    };
    assert_eq!(slice("GUID"), Some("10,11"));
    assert_eq!(slice("guid"), Some("lower"));
    assert_eq!(slice("Note"), Some("<ModOp GUID='fake'> > <"));
    assert_eq!(slice("Path"), Some("A>B<ModOp"));
    assert_eq!(slice("Empty"), Some(""));
    assert_eq!(slice("Tail"), Some("z"));
    assert_eq!(slice("Missing"), None);
    assert_eq!(doc.attr_value_source_span(doc.root(), "GUID"), None);
    for attr in doc.attrs(root) {
        let range = doc.attr_value_source_span(root, attr.name()).unwrap();
        assert_eq!(&text[range], attr.raw_value(), "{}", attr.name());
    }
    let two = "<Root GUID=\"UP\" guid=\"low\"/>";
    let doc = Document::parse(two).unwrap();
    let root = doc.root_element().unwrap();
    assert_eq!(
        doc.attr_value_source_span(root, "GUID").map(|r| &two[r]),
        Some("UP")
    );
    assert_eq!(
        doc.attr_value_source_span(root, "guid").map(|r| &two[r]),
        Some("low")
    );
}

#[test]
fn source_spans_are_none_for_edited_and_unclosed_elements() {
    let mut doc = Document::parse("<Root><A x=\"1\">t</A><B /></Root>").unwrap();
    let root = doc.root_element().unwrap();
    let a = doc.children_named(root, "A").next().unwrap();
    assert!(doc.element_source_span(a).is_some());
    assert!(doc.attr_value_source_span(a, "x").is_some());
    doc.set_attr(a, "x", "2").unwrap();
    assert_eq!(doc.element_source_span(a), None);
    assert_eq!(doc.attr_value_source_span(a, "x"), None);
    let created = doc.new_element("C").unwrap();
    assert_eq!(doc.element_source_span(created), None);

    let text = "<ModOps><Broken><Good /><Also /></ModOps>";
    let tolerant = Document::parse(text).unwrap();
    assert!(!tolerant.diagnostics().is_empty());
    let root = tolerant.root_element().unwrap();
    let broken = tolerant.children_named(root, "Broken").next().unwrap();
    assert_eq!(tolerant.element_source_span(broken), None);
    let good = tolerant.children_named(broken, "Good").next().unwrap();
    assert_eq!(
        tolerant.element_source_span(good).map(|r| &text[r]),
        Some("<Good />")
    );
    let also = tolerant.children_named(broken, "Also").next().unwrap();
    assert_eq!(
        tolerant.element_source_span(also).map(|r| &text[r]),
        Some("<Also />")
    );

    let unclosed = "<ModOps><ModOp GUID=\"1\" Type=\"add\">";
    let tolerant = Document::parse(unclosed).unwrap();
    let root = tolerant.root_element().unwrap();
    let modop = tolerant.children_named(root, "ModOp").next().unwrap();
    assert_eq!(tolerant.element_source_span(modop), None);
}

#[test]
fn apply_source_edits_takes_any_order_skips_overlaps_and_past_the_end() {
    let edit = |start, end, text: &str| (start, end, text.to_owned());
    // Given out of order: both edits apply at their own offsets.
    assert_eq!(
        apply_source_edits("abcdef", &[edit(4, 5, "X"), edit(1, 3, "Y")]),
        "aYdXf"
    );
    // Overlapping: the second edit is skipped, the first stands.
    assert_eq!(
        apply_source_edits("abcdef", &[edit(1, 3, "Y"), edit(2, 4, "Z")]),
        "aYdef"
    );
    // Past the end: skipped, the text before and after stays as it was.
    assert_eq!(
        apply_source_edits("abcdef", &[edit(4, 10, "Z"), edit(1, 2, "Y")]),
        "aYcdef"
    );
    assert_eq!(apply_source_edits("abcdef", &[]), "abcdef");
}
