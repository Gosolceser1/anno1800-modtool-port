//! Unit-style tests for the shared infrastructure: XPath subset, pretty
//! serialization, C# line/InnerText helpers, import, copy and safe writes.

mod support;

use std::fs;

use modtool_core::asset_xml::{Document, NodeKind};
use modtool_tools::common::{
    ToolsError, all_comment_nodes, copy_tree, csharp_inner_text, ensure_output_not_input,
    find_prefixed_xml, import_node, inner_xml_contains, previous_csharp_sibling,
};
use modtool_tools::pretty::{empty_document_bytes, serialize_pretty, serialize_pretty_bytes};
use modtool_tools::xpath::{select_nodes, select_single};
use support::Workspace;

const XPATH_XML: &str = r#"<Root>
  <Asset id="1">
    <Template>Product</Template>
    <Values>
      <Standard><GUID>1</GUID></Standard>
      <FactoryInputs>
        <Item><Product>P1</Product><Amount>1</Amount></Item>
        <Item><Product>P2</Product><Amount>2</Amount></Item>
      </FactoryInputs>
    </Values>
  </Asset>
  <Asset id="2">
    <Template>FarmBuilding</Template>
    <Values><Standard><GUID>2</GUID></Standard></Values>
  </Asset>
  <Asset id="3">
    <Template>Product</Template>
    <Values>
      <Standard><GUID>3</GUID></Standard>
      <FactoryInputs><Item><Product>P3</Product></Item></FactoryInputs>
    </Values>
  </Asset>
  <Other><Template>Ship</Template></Other>
  <Traders>
    <Item><TraderName>A</TraderName><Id>1</Id></Item>
    <Item><TraderName>B'Q</TraderName><Id>2</Id></Item>
  </Traders>
</Root>"#;

fn text_of(document: &Document, node: modtool_core::asset_xml::NodeId) -> String {
    csharp_inner_text(document, node)
}

// ---------------------------------------------------------------------------
// XPath subset
// ---------------------------------------------------------------------------

#[test]
fn xpath_selects_absolute_relative_and_predicate_forms_used_by_the_tools() {
    let document = Document::parse(XPATH_XML).unwrap();
    let root = document.root_element().unwrap();

    // //Asset[Template='Product' or Template='FarmBuilding'].
    let assets = select_nodes(
        &document,
        root,
        "//Asset[Template='Product' or Template='FarmBuilding']",
    )
    .unwrap();
    assert_eq!(assets.len(), 3);
    assert_eq!(
        assets
            .iter()
            .map(|node| document.attr(*node, "id").unwrap().into_owned())
            .collect::<Vec<_>>(),
        vec!["1", "2", "3"]
    );

    // Absolute single-slash path from the document root.
    let guids = select_nodes(&document, root, "/Root/Asset/Values/Standard/GUID").unwrap();
    assert_eq!(
        guids
            .iter()
            .map(|node| text_of(&document, *node))
            .collect::<Vec<_>>(),
        vec!["1", "2", "3"]
    );

    // Attribute predicate and numeric comparison.
    let two = select_nodes(&document, root, "//Asset[@id='2']").unwrap();
    assert_eq!(two.len(), 1);
    assert_eq!(
        text_of(&document, document.child(two[0], "Template").unwrap()),
        "FarmBuilding"
    );
    let two_numeric = select_nodes(&document, root, "//Asset[Values/Standard/GUID=2]").unwrap();
    assert_eq!(two_numeric.len(), 1);
    assert_eq!(
        text_of(
            &document,
            document.child(two_numeric[0], "Template").unwrap()
        ),
        "FarmBuilding"
    );
    let three = select_nodes(&document, root, "//Asset[Values/Standard/GUID=\"3\"]").unwrap();
    assert_eq!(three.len(), 1);

    // `//*` includes the root element.
    let all = select_nodes(&document, root, "//*").unwrap();
    assert!(all.len() > assets.len());
    assert_eq!(document.name(all[0]), Some("Root"));

    // Relative descendant path with wildcard, as used by CreateResult.
    let asset_one = assets[0];
    let products = select_nodes(&document, asset_one, "Values//FactoryInputs/*/Product").unwrap();
    assert_eq!(
        products
            .iter()
            .map(|node| text_of(&document, *node))
            .collect::<Vec<_>>(),
        vec!["P1", "P2"]
    );

    // Positional predicates.
    let first = select_single(&document, asset_one, "Values/FactoryInputs/Item[1]/Product")
        .unwrap()
        .unwrap();
    assert_eq!(text_of(&document, first), "P1");
    let last = select_single(
        &document,
        asset_one,
        "Values/FactoryInputs/Item[last()]/Product",
    )
    .unwrap()
    .unwrap();
    assert_eq!(text_of(&document, last), "P2");

    // contains() with a nested predicate, and not().
    let farms = select_nodes(&document, root, "//Asset[./Template[contains(., 'Farm')]]").unwrap();
    assert_eq!(farms.len(), 1);
    assert_eq!(
        text_of(&document, document.child(farms[0], "Template").unwrap()),
        "FarmBuilding"
    );
    let not_products = select_nodes(
        &document,
        root,
        "//Asset[not(contains(Template, 'Product'))]",
    )
    .unwrap();
    assert_eq!(not_products.len(), 1);
    assert_eq!(
        text_of(
            &document,
            document.child(not_products[0], "Template").unwrap()
        ),
        "FarmBuilding"
    );

    // SortList predicate; doubled quote is an extension for apostrophes.
    let trader = select_single(&document, root, "//Traders/Item[TraderName='A']/Id")
        .unwrap()
        .unwrap();
    assert_eq!(text_of(&document, trader), "1");
    let quoted = select_single(&document, root, "//Traders/Item[TraderName='B''Q']/Id")
        .unwrap()
        .unwrap();
    assert_eq!(text_of(&document, quoted), "2");

    // Attached context: // is document-wide, not relative to the context node.
    let all_assets = select_nodes(&document, asset_one, "//Asset").unwrap();
    assert_eq!(all_assets.len(), 3);

    // Real `filter_all.txt` expression (AutoIt prefixes it with "Values//"):
    // from a Product asset it reaches the sibling FarmBuilding asset. This
    // exercises the `..` parent steps after a descendant-or-self expansion.
    let farm_region = select_nodes(
        &document,
        asset_one,
        "Values//../../Asset[./Template[contains(., 'Farm')]]/Values/Standard/GUID",
    )
    .unwrap();
    assert_eq!(farm_region.len(), 1);
    assert_eq!(text_of(&document, farm_region[0]), "2");
}

#[test]
fn xpath_handles_addmodtopck_and_spline_expressions() {
    let modops = Document::parse(
        r#"<ModOps>
  <ModOp GUID="1"><Asset><Values><Standard><GUID>500</GUID></Standard></Values></Asset></ModOp>
  <ModOp GUID="2"><Item><Building>77</Building><Asset>88</Asset></Item></ModOp>
  <ModOp GUID="3"><Asset><Values><Trigger><TriggerActions><Item><TriggerAction><Values><ActionUnlockAsset><UnhideAssets><Item><Asset>99</Asset></Item></UnhideAssets></ActionUnlockAsset></Values></TriggerAction></Item></TriggerActions></Values></Asset></ModOp>
</ModOps>"#,
    )
    .unwrap();
    let root = modops.root_element().unwrap();
    for expression in [
        "//ModOp[Asset/Values/Standard/GUID=\"500\"]",
        "/ModOps/ModOp[Asset/Values/Standard/GUID=500]",
        "//ModOp[Item/Building=\"77\"]",
        "//ModOp[Item/Asset=88]",
        "/ModOps/ModOp[Asset/Values/Trigger/TriggerActions/Item/TriggerAction/Values/ActionUnlockAsset/UnhideAssets/Item/Asset=99]",
    ] {
        let selected = select_nodes(&modops, root, expression).unwrap();
        assert_eq!(selected.len(), 1, "{expression}");
        assert_eq!(modops.name(selected[0]), Some("ModOp"));
    }

    let world_map = Document::parse(support::WORLD_MAP_XML).unwrap();
    let root = world_map.root_element().unwrap();
    let nodes = select_nodes(
        &world_map,
        root,
        "//SplineData/v[Name='110934_103943']/ApproximationPoints/i",
    )
    .unwrap();
    assert_eq!(nodes.len(), 1);
    assert_eq!(
        select_single(
            &world_map,
            root,
            "//SplineData/v[Name='103943_110934']/ControlPoints/i/x"
        )
        .unwrap()
        .map(|node| text_of(&world_map, node)),
        Some("7.000000".to_owned())
    );
    let missing = select_nodes(
        &world_map,
        root,
        "//SplineData/v[Name='no_such']/ApproximationPoints/i",
    )
    .unwrap();
    assert!(missing.is_empty());
}

#[test]
fn xpath_on_detached_clone_resolves_inside_the_subtree() {
    let mut document = Document::parse(support::WORLD_MAP_XML).unwrap();
    let root = document.root_element().unwrap();
    let v = select_single(&document, root, "//SplineData/v[Name='110934_103943']")
        .unwrap()
        .unwrap();
    let clone = document.clone_subtree(v).unwrap();
    // //Name on the detached <v> clone finds its child, not the clone root.
    let name = select_single(&document, clone, "//Name").unwrap().unwrap();
    assert_eq!(text_of(&document, name), "110934_103943");
    // //Id finds the direct Id; //i finds control/approximation points.
    let id = select_single(&document, clone, "//Id").unwrap().unwrap();
    assert_eq!(text_of(&document, id), "51");
    assert_eq!(select_nodes(&document, clone, "//i").unwrap().len(), 2);
    // The clone root itself is not matched by //v (root of navigator).
    assert!(select_nodes(&document, clone, "//v").unwrap().is_empty());
}

#[test]
fn xpath_reports_unsupported_and_malformed_expressions() {
    let document = Document::parse(XPATH_XML).unwrap();
    let root = document.root_element().unwrap();
    let empty = select_nodes(&document, root, "").unwrap_err();
    assert!(matches!(empty, ToolsError::XPath { .. }), "{empty:?}");
    let malformed = select_nodes(&document, root, "//Asset[").unwrap_err();
    assert!(
        matches!(malformed, ToolsError::XPath { .. }),
        "{malformed:?}"
    );
    let unsupported = select_nodes(&document, root, "//Asset[position() mod 2 = 1]").unwrap_err();
    assert!(
        matches!(
            unsupported,
            ToolsError::UnsupportedXPath { .. } | ToolsError::XPath { .. }
        ),
        "{unsupported:?}"
    );
}

// ---------------------------------------------------------------------------
// Pretty serializer
// ---------------------------------------------------------------------------

#[test]
fn pretty_matches_dotnet_indentation_and_mixed_content_formatting() {
    let document = Document::parse(
        "<ModOps>\n  <ModOp GUID='1'>\n    <A>x</A>\n    <Empty></Empty>\n    <Mixed> t <D>d</D> u </Mixed>\n    <InlineComment>x<!-- note -->y</InlineComment>\n    <C><![CDATA[cd <data>]]></C>\n    <Quoted attr='a&amp;b&quot;c'>v</Quoted>\n    <Block><!-- kept --></Block>\n  </ModOp>\n</ModOps>\n",
    )
    .unwrap();
    let expected_lf = "<ModOps>\n  <ModOp GUID=\"1\">\n    <A>x</A>\n    <Empty />\n    <Mixed> t <D>d</D> u </Mixed>\n    <InlineComment>x<!-- note -->y</InlineComment>\n    <C><![CDATA[cd <data>]]></C>\n    <Quoted attr=\"a&amp;b&quot;c\">v</Quoted>\n    <Block>\n      <!-- kept -->\n    </Block>\n  </ModOp>\n</ModOps>";
    assert_eq!(
        serialize_pretty(&document),
        expected_lf.replace('\n', "\r\n")
    );
    // No XML declaration and no trailing newline.
    let pretty = serialize_pretty(&document);
    assert!(!pretty.contains("<?xml"));
    assert!(!pretty.ends_with('\n'));
    // Re-serializing the pretty text is idempotent.
    let reparsed = Document::parse(&pretty).unwrap();
    assert_eq!(serialize_pretty(&reparsed), pretty);
}

#[test]
fn pretty_preserves_declarations_and_source_encoding_bom() {
    // UTF-8 with declared encoding, no source BOM: declaration kept, no BOM added.
    let document = Document::parse_bytes(
        b"<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<ModOps><ModOp><A>x</A></ModOp></ModOps>",
    )
    .unwrap();
    let bytes = serialize_pretty_bytes(&document);
    assert!(bytes.starts_with(b"<?xml version=\"1.0\" encoding=\"utf-8\"?>"));
    assert!(!bytes.starts_with(&[0xEF, 0xBB, 0xBF]));

    // UTF-8 BOM input without a declaration: BOM preserved (C# dropped it).
    let bom_input = b"\xEF\xBB\xBF<ModOps><ModOp><A>x</A></ModOp></ModOps>";
    let document = Document::parse_bytes(bom_input).unwrap();
    let bytes = serialize_pretty_bytes(&document);
    assert!(bytes.starts_with(&[0xEF, 0xBB, 0xBF, b'<']));

    // Windows-1252: bytes stay single-byte and the declaration is preserved.
    let mut cp1252 = b"<?xml version=\"1.0\" encoding=\"windows-1252\"?>\r\n<Root>".to_vec();
    cp1252.push(0xFC); // ü
    cp1252.extend_from_slice(b"</Root>");
    let document = Document::parse_bytes(&cp1252).unwrap();
    let bytes = serialize_pretty_bytes(&document);
    assert!(!bytes.starts_with(&[0xEF, 0xBB, 0xBF]));
    assert!(bytes.windows(1).any(|byte| byte == [0xFC]));
    assert!(bytes.starts_with(b"<?xml version=\"1.0\" encoding=\"windows-1252\"?>"));
    // The bytes are single-byte CP1252, not UTF-8 (0xFC is not valid UTF-8).
    assert!(!bytes.windows(2).any(|window| window == [0xC3, 0xBC]));
    let text: String = bytes
        .iter()
        .map(|byte| if *byte == 0xFC { 'ü' } else { *byte as char })
        .collect();
    assert!(text.contains("Root>") && text.contains('ü'));

    // UTF-16 LE with BOM stays UTF-16 LE with BOM.
    let utf16_text = "<?xml version=\"1.0\" encoding=\"utf-16\"?>\r\n<Root>ü</Root>";
    let mut utf16 = vec![0xFF, 0xFE];
    for unit in utf16_text.encode_utf16() {
        utf16.extend_from_slice(&unit.to_le_bytes());
    }
    let document = Document::parse_bytes(&utf16).unwrap();
    let bytes = serialize_pretty_bytes(&document);
    assert!(bytes.starts_with(&[0xFF, 0xFE]));
    assert!(bytes.len() > 20);
}

#[test]
fn pretty_escapes_text_and_attributes_like_net_xml_writer() {
    let document =
        Document::parse("<R a=\"x&#10;y&#13;z\" b=\"&lt;&gt;&amp;&quot;\">t &amp; &lt; &gt;</R>")
            .unwrap();
    assert_eq!(
        serialize_pretty(&document),
        "<R a=\"x&#xA;y&#xD;z\" b=\"&lt;&gt;&amp;&quot;\">t &amp; &lt; &gt;</R>"
    );
    // Invalid characters outside CP1252 in a CP1252 document become numeric refs.
    let cp1252 = b"<?xml version=\"1.0\" encoding=\"windows-1252\"?><R>\xFC</R>";
    let document = Document::parse_bytes(cp1252).unwrap();
    assert_eq!(
        serialize_pretty(&document),
        "<?xml version=\"1.0\" encoding=\"windows-1252\"?>\r\n<R>ü</R>"
    );
}

#[test]
fn pretty_empty_root_and_empty_document_bytes_cover_generated_modops() {
    let parsed = Document::parse("<ModOps></ModOps>").unwrap();
    // The tolerant DOM cannot distinguish loaded-explicit from created empty
    // elements; the generic writer emits `<ModOps />`.
    assert_eq!(serialize_pretty(&parsed), "<ModOps />");
    // Generated empty ModOps files are special-cased to the exact C# bytes.
    assert_eq!(empty_document_bytes("ModOps"), b"<ModOps>\r\n</ModOps>");
    let reparsed = Document::parse_bytes(&empty_document_bytes("ModOps")).unwrap();
    assert_eq!(serialize_pretty(&reparsed), "<ModOps />");
}

// ---------------------------------------------------------------------------
// C# text/line helpers
// ---------------------------------------------------------------------------

#[test]
fn inner_text_skips_whitespace_nodes_and_ignores_comments() {
    let document =
        Document::parse("<A>\n  <B>hello</B>\n  <!-- comment -->\n  <C>wor<D>ld</D></C>\n</A>")
            .unwrap();
    let root = document.root_element().unwrap();
    assert_eq!(csharp_inner_text(&document, root), "helloworld");
    let b = document.child(root, "B").unwrap();
    assert_eq!(csharp_inner_text(&document, b), "hello");
    // Whitespace-only text node alone.
    let spaced = Document::parse("<A> <B> </B> </A>").unwrap();
    assert_eq!(
        csharp_inner_text(&spaced, spaced.root_element().unwrap()),
        ""
    );
}

#[test]
fn inner_xml_contains_and_previous_sibling_helpers() {
    let document = Document::parse(
        "<R>\n  <K>180023_180025</K>\n  <K attr=\"x\">plain<Inner>180023</Inner></K>\n  <V><Name>180023_180025</Name></V>\n</R>",
    )
    .unwrap();
    let root = document.root_element().unwrap();
    let ks: Vec<_> = document.children_named(root, "K").collect();
    assert!(inner_xml_contains(&document, ks[0], "180023"));
    assert!(inner_xml_contains(&document, ks[1], "180023"));
    assert!(!inner_xml_contains(&document, ks[0], "999"));
    // previous sibling skips the whitespace-only text nodes.
    let v = document.child(root, "V").unwrap();
    let previous = previous_csharp_sibling(&document, v).unwrap();
    assert_eq!(previous, ks[1]);
    assert_eq!(document.name(previous), Some("K"));
}

#[test]
fn comments_at_top_level_are_collected() {
    let document =
        Document::parse("<!--before--><Root><!--inside--><A/><!--inside2--></Root><!--after-->")
            .unwrap();
    let comments = all_comment_nodes(&document);
    assert_eq!(
        comments
            .iter()
            .map(|node| document.comment(*node).unwrap())
            .collect::<Vec<_>>(),
        vec!["before", "inside", "inside2", "after"]
    );
}

// ---------------------------------------------------------------------------
// Import and copy
// ---------------------------------------------------------------------------

#[test]
fn import_node_strips_whitespace_but_keeps_attributes_comments_and_values() {
    let source = Document::parse(
        "<Src>\n  <Item a=\"1\">\n    <Value>v</Value>\n    <!-- c -->\n    <Empty></Empty>\n  </Item>\n</Src>",
    )
    .unwrap();
    let mut target = Document::parse("<Dst></Dst>").unwrap();
    let target_root = target.root_element().unwrap();
    let item = source
        .root_element()
        .and_then(|root| source.child(root, "Item"))
        .unwrap();
    let imported = import_node(&mut target, &source, item).unwrap().unwrap();
    target.append_child(target_root, imported).unwrap();
    let pretty = serialize_pretty(&target);
    assert_eq!(
        pretty,
        "<Dst>\r\n  <Item a=\"1\">\r\n    <Value>v</Value>\r\n    <!-- c -->\r\n    <Empty />\r\n  </Item>\r\n</Dst>"
    );
    // A whitespace-only text node imports as nothing.
    let text = source
        .children(item)
        .find(|node| source.node_kind(*node) == Some(NodeKind::Text))
        .unwrap();
    assert!(import_node(&mut target, &source, text).unwrap().is_none());
}

#[test]
fn copy_all_reproduces_legacy_force_rules_and_reports_failures() {
    let workspace = Workspace::new();
    workspace.write("src/top.txt", "source-top");
    workspace.write("src/sub/nested.txt", "source-nested");
    workspace.write("src/sub/deeper/x.txt", "source-x");
    workspace.write("dst/top.txt", "existing-top");
    workspace.write("dst/sub/nested.txt", "existing-nested");

    // CopyAll: top-level file existing and force=false -> skipped; nested files
    // are overwritten because recursive calls always use force=true.
    let report = copy_tree(&workspace.path("src"), &workspace.path("dst"), true, false).unwrap();
    assert_eq!(workspace.read("dst/top.txt"), "existing-top");
    assert_eq!(workspace.read("dst/sub/nested.txt"), "source-nested");
    assert_eq!(workspace.read("dst/sub/deeper/x.txt"), "source-x");
    assert!(report.files_skipped_existing >= 1);
    assert!(report.log.iter().any(|line| line.starts_with("Copying ")));
    assert!(
        report
            .log
            .iter()
            .any(|line| line == "top.txt already exists.")
    );

    // force=true overwrites the top-level file too.
    let report = copy_tree(&workspace.path("src"), &workspace.path("dst"), false, true).unwrap();
    assert_eq!(workspace.read("dst/top.txt"), "source-top");
    assert_eq!(report.files_copied, 3);
    assert!(report.log.is_empty());

    // Refuses to recurse into its own subtree (C# would loop forever).
    let error = copy_tree(
        &workspace.path("src"),
        &workspace.path("src/inside"),
        false,
        false,
    )
    .unwrap_err();
    assert!(matches!(error, ToolsError::UnsafePath(_)), "{error:?}");
    // Missing source is a structured error.
    let error = copy_tree(
        &workspace.path("missing"),
        &workspace.path("dst2"),
        false,
        false,
    )
    .unwrap_err();
    assert!(
        matches!(error, ToolsError::MissingDirectory(_)),
        "{error:?}"
    );
}

#[test]
fn write_atomic_overwrites_existing_and_guards_apply() {
    let workspace = Workspace::new();
    let output = workspace.write("out/a.txt", "old");
    modtool_tools::common::write_atomic(&output, b"new").unwrap();
    assert_eq!(workspace.read("out/a.txt"), "new");
    // No temp files are left behind.
    let entries: Vec<_> = fs::read_dir(workspace.path("out"))
        .unwrap()
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(entries, vec!["a.txt"]);

    let input = workspace.write("in/source.xml", "<a />");
    let error = ensure_output_not_input(&input, &[input.as_path()]).unwrap_err();
    assert!(matches!(error, ToolsError::UnsafePath(_)), "{error:?}");
    // Writing to a directory is refused.
    let error = modtool_tools::common::write_atomic(&workspace.path("in"), b"x").unwrap_err();
    assert!(matches!(error, ToolsError::UnsafePath(_)), "{error:?}");
}

#[test]
fn find_prefixed_xml_is_case_insensitive_and_sorted() {
    let workspace = Workspace::new();
    workspace.write("dir/1001 [Beta].xml", "<a />");
    workspace.write("dir/1001 [alpha].xml", "<a />");
    workspace.write("dir/1001 [alpha].txt", "no");
    workspace.write("dir/2002 [Other].xml", "<a />");
    let matches = find_prefixed_xml(&workspace.path("dir"), "1001 [").unwrap();
    let names: Vec<_> = matches
        .iter()
        .map(|path| path.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, vec!["1001 [alpha].xml", "1001 [Beta].xml"]);
    // A literal prefix that includes a bracket is not treated as a wildcard.
    let matches = find_prefixed_xml(&workspace.path("dir"), "1001 [?[").unwrap();
    assert!(matches.is_empty());
    let error = find_prefixed_xml(&workspace.path("nope"), "").unwrap_err();
    assert!(matches!(error, ToolsError::MissingDirectory(_)));
}

#[test]
fn find_prefixed_xml_lists_in_windows_order() {
    let workspace = Workspace::new();
    for name in ["-m", "1", "a", "B1", "b10", "b9", "k", "_u"] {
        workspace.write(&format!("dir/{name}.xml"), "<a />");
    }
    let names: Vec<_> = find_prefixed_xml(&workspace.path("dir"), "")
        .unwrap()
        .into_iter()
        .map(|path| path.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    assert_eq!(
        names,
        [
            "-m.xml", "1.xml", "a.xml", "B1.xml", "b10.xml", "b9.xml", "k.xml", "_u.xml"
        ]
    );
}

#[test]
fn find_prefixed_xml_takes_first_match_in_windows_order() {
    let workspace = Workspace::new();
    workspace.write("dir/a.xml", "<a />");
    workspace.write("dir/_u.xml", "<a />");
    let first = find_prefixed_xml(&workspace.path("dir"), "")
        .unwrap()
        .into_iter()
        .next()
        .unwrap();
    assert_eq!(first.file_name().unwrap(), "a.xml");
}

#[test]
fn copy_tree_files_follow_windows_order() {
    let workspace = Workspace::new();
    for name in ["-m", "1", "a", "B1", "b10", "b9", "k", "_u"] {
        workspace.write(&format!("src/{name}.txt"), name);
    }
    let report = copy_tree(&workspace.path("src"), &workspace.path("dst"), true, false).unwrap();
    let names: Vec<_> = report
        .log
        .iter()
        .map(|line| line.rsplit('\\').next().unwrap().to_owned())
        .collect();
    assert_eq!(
        names,
        [
            "-m.txt", "1.txt", "a.txt", "B1.txt", "b10.txt", "b9.txt", "k.txt", "_u.txt"
        ]
    );
}

#[test]
fn copy_tree_directories_follow_windows_order() {
    let workspace = Workspace::new();
    for name in ["-m", "1", "a", "B1", "b10", "b9", "k", "_u"] {
        fs::create_dir_all(workspace.path(&format!("src/{name}"))).unwrap();
    }
    let dst = workspace.path("dst");
    fs::create_dir_all(&dst).unwrap();
    for name in ["a", "B1", "b10", "b9", "k", "_u"] {
        fs::write(dst.join(name), b"block").unwrap();
    }
    let error = copy_tree(&workspace.path("src"), &dst, false, false).unwrap_err();
    let expected = dst.join("a");
    match error {
        ToolsError::UnsafePath(message) => {
            assert!(
                message.contains(&expected.display().to_string()),
                "{message}"
            )
        }
        other => panic!("unexpected error: {other:?}"),
    }
}
