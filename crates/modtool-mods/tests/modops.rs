use modtool_mods::{Guid, IssueCode, ModOpsDocument, Severity, guid_list, names_guid};

const COMPACT: &str = "<ModOps><ModOp GUID=\"400002\" Type=\"Replace\" Path=\"/\"><Asset><Template>Achievement</Template><Values><Standard><GUID>400002</GUID><Name>Winter</Name></Standard><Data><Text>A &amp; B</Text></Data></Values></Asset></ModOp></ModOps>";

const LEGACY_MULTILINE: &str = "<?xml version=\"1.0\"?>\n<ModOps>\n  <ModOp GUID=\"114327\" Type=\"replace\" Path=\"//AllowedFertilities\">\n\t  <AllowedFertilities>\n\t\t<Item>\n\t\t  <Fertility>114343</Fertility>\n\t\t  <!-- Flachs-Fruchtbarkeit -->\n\t\t</Item>\n\t  </AllowedFertilities>\n  </ModOp>\n</ModOps>\n";

fn errors(doc: &ModOpsDocument) -> Vec<IssueCode> {
    doc.errors().map(|issue| issue.code).collect()
}

fn warnings(doc: &ModOpsDocument) -> Vec<IssueCode> {
    doc.warnings().map(|issue| issue.code).collect()
}

#[test]
fn parses_compact_splitter_wrapper_without_altering_payload() {
    let doc = ModOpsDocument::parse(COMPACT).unwrap();
    assert!(doc.is_valid(), "unexpected issues: {:?}", doc.issues());
    assert_eq!(doc.root_name(), Some("ModOps"));
    assert_eq!(doc.ops().len(), 1);
    let op = &doc.ops()[0];
    assert_eq!(op.index, 1);
    assert_eq!(op.guid, Some(Guid::new(400_002)));
    assert_eq!(op.guid_raw.as_deref(), Some("400002"));
    assert_eq!(op.op_type, "Replace");
    assert_eq!(op.path.as_deref(), Some("/"));
    assert_eq!(
        op.raw,
        "<ModOp GUID=\"400002\" Type=\"Replace\" Path=\"/\"><Asset><Template>Achievement</Template><Values><Standard><GUID>400002</GUID><Name>Winter</Name></Standard><Data><Text>A &amp; B</Text></Data></Values></Asset></ModOp>"
    );
    // The splitter emits one ModOp per file, so the body is exactly that op.
    assert_eq!(doc.inner(), op.raw);
    let asset = op.asset().unwrap();
    assert_eq!(asset.guid, Some(Guid::new(400_002)));
    assert_eq!(asset.guid_raw.as_deref(), Some("400002"));
    assert_eq!(asset.template.as_deref(), Some("Achievement"));
    assert_eq!(asset.name.as_deref(), Some("Winter"));
    assert_eq!(doc.standard_guids(), &[Guid::new(400_002)]);
    // Referenced GUIDs: ModOp/@GUID and the embedded Standard/GUID.
    assert_eq!(
        doc.referenced_guids(),
        &[Guid::new(400_002), Guid::new(400_002)]
    );
    // The DOM source is untouched by inspection.
    assert_eq!(doc.source(), COMPACT);
}

#[test]
fn parses_beautified_legacy_wrapper_and_preserves_comments_and_indentation() {
    let doc = ModOpsDocument::parse(LEGACY_MULTILINE).unwrap();
    assert!(doc.is_valid(), "unexpected issues: {:?}", doc.issues());
    assert_eq!(doc.ops().len(), 1);
    let op = &doc.ops()[0];
    assert_eq!(op.guid, Some(Guid::new(114_327)));
    assert_eq!(op.op_type, "replace");
    assert_eq!(op.path.as_deref(), Some("//AllowedFertilities"));
    assert!(op.assets.is_empty());
    // `inner()` is the exact root body: wrapper-line whitespace around the
    // operation stays in the body, while `ModOp::raw` is the element itself.
    assert!(doc.inner().starts_with("\n  <ModOp GUID=\"114327\""));
    assert!(doc.inner().ends_with("  </ModOp>\n"));
    assert_eq!(doc.inner().trim(), op.raw);
    assert!(op.raw.contains("<!-- Flachs-Fruchtbarkeit -->"));
    assert!(op.raw.contains("\n\t  <AllowedFertilities>"));
    assert_eq!(doc.source(), LEGACY_MULTILINE);
}

#[test]
fn reports_missing_or_foreign_roots() {
    let empty = ModOpsDocument::parse("").unwrap();
    assert!(!empty.is_valid());
    assert!(errors(&empty).contains(&IssueCode::MissingRoot));
    assert!(empty.ops().is_empty());
    assert_eq!(empty.root_name(), None);

    let foreign = ModOpsDocument::parse("<AssetList><Asset/></AssetList>").unwrap();
    assert!(!foreign.is_valid());
    assert!(errors(&foreign).contains(&IssueCode::UnexpectedRoot));
    assert!(foreign.ops().is_empty());
    assert_eq!(foreign.root_name(), Some("AssetList"));
    let issue = foreign
        .errors()
        .find(|issue| issue.code == IssueCode::UnexpectedRoot)
        .unwrap();
    assert!(issue.message.contains("AssetList"));

    let bare_modop = ModOpsDocument::parse("<ModOp GUID=\"1\" Type=\"add\" Path=\"/\"/>").unwrap();
    assert!(!bare_modop.is_valid());
    assert!(errors(&bare_modop).contains(&IssueCode::UnexpectedRoot));
}

#[test]
fn reports_missing_guid_and_keeps_the_operation_visible() {
    let missing_guid =
        ModOpsDocument::parse("<ModOps><ModOp Type=\"Replace\" Path=\"/\"/></ModOps>").unwrap();
    assert_eq!(errors(&missing_guid), vec![IssueCode::MissingGuid]);
    let op = &missing_guid.ops()[0];
    assert_eq!(op.guid, None);
    assert_eq!(op.guid_raw, None);
    assert_eq!(op.op_type, "Replace");
    assert_eq!(op.path.as_deref(), Some("/"));
    let issue = missing_guid.errors().next().unwrap();
    assert_eq!(issue.op, Some(1));
    assert_eq!(issue.severity, Severity::Error);
}

#[test]
fn reports_invalid_guid_spellings() {
    for raw in ["0142", "abc", "-5", " 5", "5 ", "4294967296"] {
        let xml = format!("<ModOps><ModOp GUID=\"{raw}\" Type=\"add\" Path=\"/\"/></ModOps>");
        let doc = ModOpsDocument::parse(&xml).unwrap();
        assert!(!doc.is_valid(), "GUID {raw:?} should be rejected");
        assert!(
            errors(&doc).contains(&IssueCode::InvalidGuid),
            "GUID {raw:?} issues: {:?}",
            doc.issues()
        );
        assert!(doc.ops()[0].guid.is_none());
        assert_eq!(doc.ops()[0].guid_raw.as_deref(), Some(raw));
    }
    // Surrounding whitespace in element text is harmless formatting, but an
    // attribute value must be canonical.
    let spaced_attr =
        ModOpsDocument::parse("<ModOps><ModOp GUID=\" 5\" Type=\"add\" Path=\"/\"/></ModOps>")
            .unwrap();
    assert!(!spaced_attr.is_valid());
}

#[test]
fn accepts_comma_separated_guid_lists_for_multi_asset_ops() {
    // Legacy SAVEPUBLIC companion operations write e.g.
    // `<ModOp Type="remove" GUID="249965,269198,…" Path="…"/>`.
    let xml = "<ModOps>\
        <ModOp Type=\"remove\" GUID=\"249965,269198,269203\" Path=\"/Values/EffectForward/ForwardEffectRange\"/>\
        <ModOp Type=\"add\" GUID=\"249965,269198,269203\" Path=\"/Values/EffectForward\"><ForwardEffectRange>25</ForwardEffectRange></ModOp>\
        </ModOps>";
    let doc = ModOpsDocument::parse(xml).unwrap();
    assert!(doc.is_valid(), "issues: {:?}", doc.issues());
    let first = &doc.ops()[0];
    assert_eq!(first.guid_raw.as_deref(), Some("249965,269198,269203"));
    assert_eq!(
        first.guids,
        vec![Guid::new(249965), Guid::new(269198), Guid::new(269203)]
    );
    // `guid` stays the first GUID for single-target callers.
    assert_eq!(first.guid, Some(Guid::new(249965)));
    assert!(doc.referenced_guids().contains(&Guid::new(269203)));
    assert!(warnings(&doc).is_empty(), "warnings: {:?}", warnings(&doc));

    // Invalid list elements stay rejected: empty parts, whitespace, leading
    // zeros, non-numeric parts and a trailing comma.
    for raw in [
        "5,",
        ",5",
        "5,,6",
        "5, 6",
        "5,06",
        "5,abc",
        "5,4294967296",
        ",",
        "5,6,",
    ] {
        let xml = format!("<ModOps><ModOp GUID=\"{raw}\" Type=\"add\" Path=\"/\"/></ModOps>");
        let doc = ModOpsDocument::parse(&xml).unwrap();
        assert!(!doc.is_valid(), "GUID list {raw:?} should be rejected");
        assert!(
            errors(&doc).contains(&IssueCode::InvalidGuid),
            "GUID list {raw:?} issues: {:?}",
            doc.issues()
        );
        assert!(doc.ops()[0].guid.is_none());
        assert!(doc.ops()[0].guids.is_empty());
    }
}

#[test]
fn guid_list_splits_canonical_single_and_comma_lists() {
    assert_eq!(guid_list(""), Vec::<&str>::new());
    assert_eq!(guid_list("10"), vec!["10"]);
    assert_eq!(guid_list("10,11"), vec!["10", "11"]);
    // The game's loader splits at commas without trimming: " 11" is not 11.
    assert_eq!(guid_list("10, 11"), vec!["10", " 11"]);
}

#[test]
fn guid_list_keeps_spaces_quotes_and_empty_tokens_as_the_loader_does() {
    assert_eq!(guid_list("10,"), vec!["10"]);
    assert_eq!(guid_list(",10"), vec!["10"]);
    assert_eq!(guid_list("10,,11"), vec!["10", "11"]);
    assert_eq!(guid_list(" 10 , 11 "), vec![" 10 ", " 11 "]);
    assert_eq!(guid_list("'10', \"11\""), vec!["'10'", " \"11\""]);
    assert_eq!(guid_list(","), Vec::<&str>::new());
    assert_eq!(guid_list("  "), vec!["  "]);
}

#[test]
fn guid_list_keeps_duplicates_and_non_numeric_tokens() {
    assert_eq!(guid_list("10,10"), vec!["10", "10"]);
    assert_eq!(guid_list("10,abc"), vec!["10", "abc"]);
    assert_eq!(guid_list("pool1,pool2"), vec!["pool1", "pool2"]);
}

#[test]
fn names_guid_matches_exact_tokens_never_substrings_or_empty() {
    assert!(names_guid("10,11", "10"));
    assert!(!names_guid("10,11", " 10 "));
    assert!(names_guid("10, 11", "10"));
    assert!(!names_guid("10, 11", "11"));
    assert!(names_guid("10,11", "11"));
    assert!(!names_guid("100,101", "10"));
    assert!(!names_guid("10,11", ""));
    assert!(!names_guid("", ""));
    assert!(!names_guid("", "10"));
}

#[test]
fn missing_type_and_unknown_types_are_distinguished() {
    let missing = ModOpsDocument::parse("<ModOps><ModOp GUID=\"5\" Path=\"/\"/></ModOps>").unwrap();
    assert_eq!(errors(&missing), vec![IssueCode::MissingType]);
    assert_eq!(missing.ops()[0].op_type, "");

    let unknown = ModOpsDocument::parse(
        "<ModOps><ModOp GUID=\"5\" Type=\"frobnicate\" Path=\"/\"/></ModOps>",
    )
    .unwrap();
    assert!(unknown.is_valid(), "{:?}", unknown.issues());
    assert_eq!(warnings(&unknown), vec![IssueCode::UnknownModOpType]);
    assert_eq!(unknown.ops()[0].op_type, "frobnicate");
}

#[test]
fn path_requirements_follow_recovered_writers() {
    // Old-style new asset: addNextSibling with anchor GUID and no Path.
    let new_asset = ModOpsDocument::parse(
        "<ModOps><ModOp GUID='130248' Type=\"addnextsibling\"><Asset><Template>Trigger</Template><Values><Standard><GUID>1400000001</GUID></Standard></Values></Asset></ModOp></ModOps>",
    )
    .unwrap();
    assert!(new_asset.is_valid(), "{:?}", new_asset.issues());
    assert!(new_asset.warnings().next().is_none());
    assert_eq!(new_asset.ops()[0].guid, Some(Guid::new(130_248)));
    assert_eq!(
        new_asset.ops()[0].asset_guid(),
        Some(Guid::new(1_400_000_001))
    );
    assert_eq!(new_asset.ops()[0].path, None);

    // Replace without Path is suspicious but preserved.
    let replace_no_path =
        ModOpsDocument::parse("<ModOps><ModOp GUID=\"5\" Type=\"Replace\"/></ModOps>").unwrap();
    assert!(replace_no_path.is_valid());
    assert_eq!(warnings(&replace_no_path), vec![IssueCode::MissingPath]);
    assert_eq!(replace_no_path.ops()[0].path, None);

    // Remove/add also expect a Path; Skip does not.
    let remove_no_path =
        ModOpsDocument::parse("<ModOps><ModOp GUID=\"5\" Type=\"remove\"/></ModOps>").unwrap();
    assert_eq!(warnings(&remove_no_path), vec![IssueCode::MissingPath]);
    let skip = ModOpsDocument::parse("<ModOps><ModOp GUID=\"5\" Type=\"Skip\"/></ModOps>").unwrap();
    assert!(skip.is_valid());
    assert!(skip.warnings().next().is_none());

    // Case-insensitive type recognition.
    let mixed =
        ModOpsDocument::parse("<ModOps><ModOp GUID=\"5\" Type=\"AddNextSibling\"/></ModOps>")
            .unwrap();
    assert!(mixed.is_valid(), "{:?}", mixed.issues());
    assert!(mixed.warnings().next().is_none());
}

#[test]
fn reports_unexpected_children_text_and_malformed_xml() {
    let extra = ModOpsDocument::parse(
        "<ModOps><ModOp GUID=\"1\" Type=\"add\" Path=\"/\"/><Include File=\"x.xml\"/></ModOps>",
    )
    .unwrap();
    assert!(!extra.is_valid());
    assert_eq!(errors(&extra), vec![IssueCode::UnexpectedChild]);
    assert_eq!(extra.ops().len(), 1);

    let text = ModOpsDocument::parse(
        "<ModOps>stray text<ModOp GUID=\"1\" Type=\"add\" Path=\"/\"/></ModOps>",
    )
    .unwrap();
    assert!(!text.is_valid());
    assert!(errors(&text).contains(&IssueCode::UnexpectedText));

    let unclosed =
        ModOpsDocument::parse("<ModOps><ModOp GUID=\"1\" Type=\"add\" Path=\"/\">").unwrap();
    assert!(!unclosed.is_valid());
    assert!(
        errors(&unclosed).contains(&IssueCode::Xml)
            || errors(&unclosed).contains(&IssueCode::MalformedStructure),
        "{:?}",
        unclosed.issues()
    );

    // Whitespace and comments between operations are fine.
    let commented = ModOpsDocument::parse(
        "<?xml version=\"1.0\"?>\n<ModOps>\n  <!-- Author: Tester -->\n  <ModOp GUID=\"1\" Type=\"add\" Path=\"/\"/>\n  <!-- note -->\n</ModOps>\n",
    )
    .unwrap();
    assert!(commented.is_valid(), "{:?}", commented.issues());
    assert_eq!(commented.ops().len(), 1);
    assert!(commented.inner().contains("<!-- Author: Tester -->"));
    assert!(commented.inner().contains("<!-- note -->"));
}

#[test]
fn embedded_asset_checks_and_replace_mismatch() {
    let missing_guid = ModOpsDocument::parse(
        "<ModOps><ModOp GUID=\"7\" Type=\"addNextSibling\"><Asset><Template>Product</Template><Values><Standard><Name>NoGUID</Name></Standard></Values></Asset></ModOp></ModOps>",
    )
    .unwrap();
    assert!(missing_guid.is_valid());
    assert_eq!(
        missing_guid.warnings().map(|i| i.code).collect::<Vec<_>>(),
        vec![IssueCode::MissingAssetGuid]
    );
    assert_eq!(missing_guid.ops()[0].asset().unwrap().guid, None);
    assert_eq!(
        missing_guid.ops()[0].asset().unwrap().template.as_deref(),
        Some("Product")
    );

    let invalid_guid = ModOpsDocument::parse(
        "<ModOps><ModOp GUID=\"7\" Type=\"Replace\" Path=\"/\"><Asset><Values><Standard><GUID>007</GUID></Standard></Values></Asset></ModOp></ModOps>",
    )
    .unwrap();
    assert!(!invalid_guid.is_valid());
    let codes = errors(&invalid_guid);
    assert!(codes.contains(&IssueCode::InvalidGuid));
    // Replace targets 7 but the embedded asset declares no valid GUID; both
    // the invalid GUID and the missing effective GUID are surfaced.
    assert_eq!(invalid_guid.ops()[0].asset_guid(), None);

    let mismatch = ModOpsDocument::parse(
        "<ModOps><ModOp GUID=\"10\" Type=\"Replace\" Path=\"/\"><Asset><Values><Standard><GUID>11</GUID></Standard></Values></Asset></ModOp></ModOps>",
    )
    .unwrap();
    assert!(mismatch.is_valid());
    assert_eq!(warnings(&mismatch), vec![IssueCode::ReplaceTargetMismatch]);
    assert!(mismatch.warnings().next().unwrap().message.contains("10"));
    assert_eq!(
        mismatch.ops()[0].defined_guids(),
        vec![Guid::new(11), Guid::new(10)]
    );

    let multiple = ModOpsDocument::parse(
        "<ModOps><ModOp GUID=\"130248\" Type=\"addnextsibling\"><Asset><Values><Standard><GUID>1400000001</GUID></Standard></Values></Asset><Asset><Values><Standard><GUID>1400000002</GUID></Standard></Values></Asset></ModOp></ModOps>",
    )
    .unwrap();
    assert!(multiple.is_valid());
    assert_eq!(warnings(&multiple), vec![IssueCode::MultipleAssets]);
    assert_eq!(multiple.ops()[0].assets.len(), 2);
    assert_eq!(
        multiple.ops()[0].asset_guid(),
        Some(Guid::new(1_400_000_001))
    );
}

#[test]
fn duplicate_asset_definitions_are_reported_but_list_ops_are_not() {
    let duplicate = ModOpsDocument::parse(
        "<ModOps>\
         <ModOp GUID=\"1400000001\" Type=\"Replace\" Path=\"/\"><Asset><Values><Standard><GUID>1400000001</GUID></Standard></Values></Asset></ModOp>\
         <ModOp GUID=\"1400000001\" Type=\"Replace\" Path=\"/\"><Asset><Values><Standard><GUID>1400000001</GUID></Standard></Values></Asset></ModOp>\
         </ModOps>",
    )
    .unwrap();
    assert!(
        duplicate.is_valid(),
        "duplicates are warnings: {:?}",
        duplicate.issues()
    );
    let dup: Vec<_> = duplicate
        .warnings()
        .filter(|issue| issue.code == IssueCode::DuplicateGuid)
        .collect();
    assert_eq!(dup.len(), 1);
    assert!(dup[0].message.contains("1400000001"));
    assert!(dup[0].message.contains("ModOp 1"));
    assert!(dup[0].message.contains("ModOp 2"));

    // Two clones anchored at 130248 defining different assets are legitimate.
    let clones = ModOpsDocument::parse(
        "<ModOps>\
         <ModOp GUID=\"130248\" Type=\"addnextsibling\"><Asset><Values><Standard><GUID>1400000010</GUID></Standard></Values></Asset></ModOp>\
         <ModOp GUID=\"130248\" Type=\"addnextsibling\"><Asset><Values><Standard><GUID>1400000011</GUID></Standard></Values></Asset></ModOp>\
         </ModOps>",
    )
    .unwrap();
    assert!(clones.is_valid());
    assert!(clones.warnings().next().is_none(), "{:?}", clones.issues());

    // List operations legitimately target the same list GUID repeatedly.
    let list_ops = ModOpsDocument::parse(
        "<ModOps>\
         <ModOp GUID=\"120055\" Type=\"add\" Path=\"/Values/ProductStorageList/ProductList\"><Item><Product>1400000020</Product></Item></ModOp>\
         <ModOp GUID=\"120055\" Type=\"remove\" Path=\"/Values/ProductStorageList/ProductList/Item[Product=1400000020]\"/>\
         <ModOp GUID=\"120055\" Type=\"add\" Path=\"/Values/ProductStorageList/ProductList\"><Item><Product>1400000020</Product></Item></ModOp>\
         </ModOps>",
    )
    .unwrap();
    assert!(list_ops.is_valid(), "{:?}", list_ops.issues());
    assert!(
        list_ops.warnings().next().is_none(),
        "{:?}",
        list_ops.issues()
    );

    // A Replace target colliding with another operation's embedded asset is a
    // duplicate definition even though the embedded GUID differs from the
    // target GUID.
    let cross = ModOpsDocument::parse(
        "<ModOps>\
         <ModOp GUID=\"1400000030\" Type=\"Replace\" Path=\"/\"><Asset><Values><Standard><GUID>1400000031</GUID></Standard></Values></Asset></ModOp>\
         <ModOp GUID=\"130248\" Type=\"addnextsibling\"><Asset><Values><Standard><GUID>1400000030</GUID></Standard></Values></Asset></ModOp>\
         </ModOps>",
    )
    .unwrap();
    let codes: Vec<_> = cross.warnings().map(|issue| issue.code).collect();
    assert!(
        codes.contains(&IssueCode::DuplicateGuid),
        "{:?}",
        cross.issues()
    );
}

#[test]
fn misplaced_declarations_are_errors_and_unknown_entities_are_warnings() {
    let misplaced = ModOpsDocument::parse(
        "<ModOps><?xml version=\"1.0\"?><ModOp GUID=\"1\" Type=\"add\" Path=\"/\"/></ModOps>",
    )
    .unwrap();
    assert!(!misplaced.is_valid());
    assert!(
        errors(&misplaced).contains(&IssueCode::Xml),
        "{:?}",
        misplaced.issues()
    );

    // Legacy Anno XML occasionally contains named entities the core parser
    // leaves verbatim; they are tolerated as warnings and preserved.
    let entity = ModOpsDocument::parse(
        "<ModOps><ModOp GUID=\"1\" Type=\"add\" Path=\"/\"><Item><Name>A&nbsp;B</Name></Item></ModOp></ModOps>",
    )
    .unwrap();
    assert!(entity.is_valid(), "{:?}", entity.issues());
    assert!(warnings(&entity).contains(&IssueCode::Xml));
    assert!(entity.ops()[0].raw.contains("A&nbsp;B"));
}

#[test]
fn parses_declared_windows_1252_bytes_and_crlf() {
    let mut bytes: Vec<u8> = Vec::new();
    bytes.extend_from_slice(b"<?xml version=\"1.0\" encoding=\"ISO-8859-1\"?>\r\n<ModOps>\r\n");
    bytes.extend_from_slice(b"  <!-- Gr\xFC\xDFe -->\r\n");
    bytes.extend_from_slice(
        b"  <ModOp GUID=\"1\" Type=\"replace\" Path=\"/Values/Standard/Name\">\r\n    <Name>M\xFCller</Name>\r\n  </ModOp>\r\n",
    );
    bytes.extend_from_slice(b"</ModOps>\r\n");

    let doc = ModOpsDocument::parse_bytes(&bytes).unwrap();
    assert!(doc.is_valid(), "{:?}", doc.issues());
    assert_eq!(doc.ops().len(), 1);
    let op = &doc.ops()[0];
    assert_eq!(op.guid, Some(Guid::new(1)));
    assert_eq!(op.op_type, "replace");
    // CRLF and legacy bytes preserved in the raw payload.
    assert!(op.raw.contains("\r\n"));
    assert!(op.raw.contains("M\u{00fc}ller"));
    assert!(doc.source().contains("Gr\u{00fc}\u{00df}e"));
}

#[test]
fn issue_serialization_is_stable() {
    let doc = ModOpsDocument::parse(
        "<ModOps><ModOp Type=\"Replace\" Path=\"/\"><Asset><Values><Standard><GUID>009</GUID></Standard></Values></Asset></ModOp></ModOps>",
    )
    .unwrap();
    let json = serde_json::to_value(doc.issues()).unwrap();
    let array = json.as_array().unwrap();
    assert!(array.iter().any(|issue| issue["code"] == "missing_guid"));
    assert!(array.iter().any(|issue| issue["code"] == "invalid_guid"));
    assert!(
        array
            .iter()
            .all(|issue| issue["severity"] == "error" || issue["severity"] == "warning")
    );
    // Severity ordering helper.
    assert!(Severity::Warning < Severity::Error);
}

#[test]
fn replace_target_mismatch_checks_every_listed_guid() {
    let multi = ModOpsDocument::parse(
        "<ModOps><ModOp GUID=\"10,11\" Type=\"replace\" Path=\"/\"><Asset><Values><Standard><GUID>10</GUID></Standard></Values></Asset></ModOp></ModOps>",
    )
    .unwrap();
    assert!(multi.is_valid(), "{:?}", multi.issues());
    assert_eq!(warnings(&multi), vec![IssueCode::ReplaceTargetMismatch]);
    assert!(multi.warnings().next().unwrap().message.contains("11"));

    // order-independent and all-mismatch also warns
    for raw in ["11,10", "10,12", "10,10,11", "11,12"] {
        let xml = format!(
            "<ModOps><ModOp GUID=\"{raw}\" Type=\"replace\" Path=\"/\"><Asset><Values><Standard><GUID>10</GUID></Standard></Values></Asset></ModOp></ModOps>"
        );
        let doc = ModOpsDocument::parse(&xml).unwrap();
        assert_eq!(
            warnings(&doc),
            vec![IssueCode::ReplaceTargetMismatch],
            "GUID={raw}"
        );
    }
    // no false warning when every target matches
    let ok = ModOpsDocument::parse(
        "<ModOps><ModOp GUID=\"10\" Type=\"replace\" Path=\"/\"><Asset><Values><Standard><GUID>10</GUID></Standard></Values></Asset></ModOp></ModOps>",
    )
    .unwrap();
    assert!(warnings(&ok).is_empty());
}

#[test]
fn old_type_spellings_read_like_the_loader() {
    let xml = r#"<ModOps>
  <ModOp GUID="1" Type="Replace" Path="/"><Asset><Template>T</Template><Values><Standard><GUID>1</GUID></Standard></Values></Asset></ModOp>
  <ModOp GUID="2" Type="Add" Path="/Values"/>
  <ModOp GUID="3" Type="Remove" Path="/Values"/>
  <ModOp GUID="4" Type="AddNextSibling"/>
  <ModOp GUID="5" Type="addnextsibling"/>
  <ModOp GUID="6" Type="addnextSibling"/>
  <ModOp GUID="7" Type="addprevsibling" Path="/Values"/>
  <ModOp GUID="8" Type="Merge" Path="/Values"/>
</ModOps>"#;
    let doc = ModOpsDocument::parse(xml).unwrap();
    assert!(doc.is_valid(), "{:?}", doc.issues());
    assert!(doc.warnings().next().is_none(), "{:?}", doc.issues());
    for (index, canonical) in [
        "replace",
        "add",
        "remove",
        "addNextSibling",
        "addNextSibling",
        "addNextSibling",
        "addPrevSibling",
        "merge",
    ]
    .into_iter()
    .enumerate()
    {
        assert!(doc.ops()[index].is_type(canonical), "op {}", index + 1);
    }
    // `Replace` still counts its target GUID as defined, in any casing.
    assert_eq!(doc.ops()[0].defined_guids(), vec![Guid::new(1)]);
}
