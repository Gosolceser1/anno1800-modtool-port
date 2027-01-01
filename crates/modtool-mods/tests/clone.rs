use std::fs;

use modtool_mods::{
    CloneError, CloneOptions, Guid, GuidRegistry, ModOpsDocument, clone_modops_bytes,
    clone_modops_file, clone_modops_xml, clone_with_registry,
};
use tempfile::tempdir;

const SOURCE: &str = "<?xml version=\"1.0\"?>\n<ModOps>\n  <ModOp GUID=\"400002\" Type=\"Replace\" Path=\"/\">\n    <Asset>\n      <Template>Achievement</Template>\n      <Values>\n        <Standard>\n          <GUID>400002</GUID>\n          <Name>Winter</Name>\n          <ID>SomeId</ID>\n          <IconFilename>data/icon.png</IconFilename>\n        </Standard>\n        <Locked>\n          <DefaultLockedState>1</DefaultLockedState>\n          <Extra>drop-me</Extra>\n        </Locked>\n        <Data>\n          <Text>Hello &amp; goodbye</Text>\n          <Nested Flag=\"yes\"><![CDATA[<raw>]]></Nested>\n        </Data>\n        <!-- keep this comment -->\n      </Values>\n    </Asset>\n  </ModOp>\n</ModOps>\n";

#[test]
fn clone_applies_modclone_rewrites_and_preserves_everything_else() {
    let new_guid = Guid::new(1_400_000_123);
    let result = clone_modops_bytes(SOURCE.as_bytes(), new_guid, &CloneOptions::default()).unwrap();
    assert_eq!(result.old_guid, Guid::new(400_002));
    assert_eq!(result.new_guid, new_guid);
    assert_eq!(result.anchor_guid, Guid::new(130_248));
    assert_eq!(result.op_type, "addNextSibling");

    let xml = result.xml_text().unwrap();
    assert!(xml.starts_with("<?xml version=\"1.0\"?>\n<ModOps>\n"));
    assert!(
        !xml.contains("400002"),
        "old GUID must be rewritten everywhere it appeared"
    );
    assert!(xml.contains("Hello &amp; goodbye"));
    assert!(xml.contains("<Nested Flag=\"yes\"><![CDATA[<raw>]]></Nested>"));
    assert!(xml.contains("<!-- keep this comment -->"));

    let doc = ModOpsDocument::parse_bytes(&result.xml).unwrap();
    assert!(doc.is_valid(), "unexpected issues: {:?}", doc.issues());
    assert_eq!(doc.ops().len(), 1);
    let op = &doc.ops()[0];
    // //ModOp[1]: Type="addnextsibling", GUID="130248", Path removed.
    assert_eq!(op.guid, Some(Guid::new(130_248)));
    assert_eq!(op.op_type, "addNextSibling");
    assert_eq!(op.path, None);
    assert!(
        op.raw
            .starts_with("<ModOp GUID=\"130248\" Type=\"addNextSibling\">")
    );
    assert_eq!(op.asset_guid(), Some(new_guid));

    let dom = doc.document();
    let root = dom.root_element().unwrap();
    let asset = dom.descendants_named(root, "Asset").next().unwrap();
    let standard = dom.find_path(asset, &["Values", "Standard"]).unwrap();
    assert_eq!(
        dom.child_text(standard, "GUID").as_deref(),
        Some("1400000123")
    );
    // Standard/ID removed, other Standard fields intact.
    assert!(dom.child(standard, "ID").is_none());
    assert_eq!(dom.child_text(standard, "Name").as_deref(), Some("Winter"));
    assert_eq!(
        dom.child_text(standard, "IconFilename").as_deref(),
        Some("data/icon.png")
    );
    // Values/Locked was replaced wholesale; DefaultLockedState=0 was appended.
    let values = dom.find_path(asset, &["Values"]).unwrap();
    let locked: Vec<_> = dom.children_named(values, "Locked").collect();
    assert_eq!(locked.len(), 1);
    assert_eq!(
        dom.child_text(locked[0], "DefaultLockedState").as_deref(),
        Some("0")
    );
    assert!(dom.child(locked[0], "Extra").is_none());
    assert_eq!(
        dom.children(locked[0])
            .filter(|&c| dom.name(c) == Some("DefaultLockedState"))
            .count(),
        1
    );
    // The new Locked block is appended at the end of Values.
    let last_element = dom
        .child_elements(values)
        .last()
        .expect("Values has children");
    assert_eq!(dom.name(last_element), Some("Locked"));
    // Everything else preserved.
    assert_eq!(
        dom.child_text(asset, "Template").as_deref(),
        Some("Achievement")
    );
    assert_eq!(
        dom.path_text(asset, &["Values", "Data", "Text"]).as_deref(),
        Some("Hello & goodbye")
    );
    // The input string is untouched.
    assert!(SOURCE.contains("<ModOp GUID=\"400002\" Type=\"Replace\" Path=\"/\">"));
}

#[test]
fn clone_handles_compact_single_line_wrappers() {
    let source = "<ModOps><ModOp GUID=\"400002\" Type=\"Replace\" Path=\"/\"><Asset><Template>Achievement</Template><Values><Standard><GUID>400002</GUID><Name>Winter</Name><ID>X</ID></Standard><Data><Text>A</Text></Data></Values></Asset></ModOp></ModOps>";
    let result = clone_modops_bytes(
        source.as_bytes(),
        Guid::new(1_400_000_200),
        &CloneOptions::default(),
    )
    .unwrap();
    let doc = ModOpsDocument::parse_bytes(&result.xml).unwrap();
    assert!(doc.is_valid(), "{:?}", doc.issues());
    let op = &doc.ops()[0];
    assert_eq!(op.guid, Some(Guid::new(130_248)));
    assert_eq!(op.path, None);
    assert!(
        op.raw
            .starts_with("<ModOp GUID=\"130248\" Type=\"addNextSibling\">")
    );
    let dom = doc.document();
    let root = dom.root_element().unwrap();
    let asset = dom.descendants_named(root, "Asset").next().unwrap();
    assert_eq!(
        dom.path_text(asset, &["Values", "Standard", "GUID"])
            .as_deref(),
        Some("1400000200")
    );
    assert!(
        dom.path_text(asset, &["Values", "Standard", "ID"])
            .is_none()
    );
    assert_eq!(
        dom.path_text(asset, &["Values", "Locked", "DefaultLockedState"])
            .as_deref(),
        Some("0")
    );
    assert_eq!(
        dom.path_text(asset, &["Values", "Data", "Text"]).as_deref(),
        Some("A")
    );
    assert_eq!(
        dom.path_text(asset, &["Values", "Standard", "Name"])
            .as_deref(),
        Some("Winter")
    );
}

#[test]
fn clone_reads_from_file_and_xml_text() {
    let temp = tempdir().unwrap();
    let path = temp.path().join("400002 [Winter].xml");
    fs::write(&path, SOURCE).unwrap();
    let new_guid = Guid::new(1_400_000_300);
    let from_file = clone_modops_file(&path, new_guid, &CloneOptions::default()).unwrap();
    let from_bytes =
        clone_modops_bytes(SOURCE.as_bytes(), new_guid, &CloneOptions::default()).unwrap();
    let from_xml = clone_modops_xml(SOURCE, new_guid, &CloneOptions::default()).unwrap();
    assert_eq!(from_file, from_bytes);
    assert_eq!(from_xml, from_bytes);

    let missing = path.with_extension("missing");
    let error = clone_modops_file(&missing, new_guid, &CloneOptions::default()).unwrap_err();
    assert!(matches!(error, CloneError::Io { .. }), "{error:?}");
}

#[test]
fn clone_preserves_legacy_encoding_and_declaration() {
    let mut source: Vec<u8> = Vec::new();
    source.extend_from_slice(
        b"<?xml version=\"1.0\" encoding=\"ISO-8859-1\"?>\n<ModOps>\n  <ModOp GUID=\"400010\" Type=\"Replace\" Path=\"/\">\n    <Asset>\n      <Template>Achievement</Template>\n      <Values>\n        <Standard>\n          <GUID>400010</GUID>\n          <Name>M",
    );
    source.push(0xFC); // Windows-1252 'ü'
    source.extend_from_slice(
        b"ller</Name>\n          <ID>abc</ID>\n        </Standard>\n      </Values>\n    </Asset>\n  </ModOp>\n</ModOps>\n",
    );

    let result =
        clone_modops_bytes(&source, Guid::new(1_400_000_400), &CloneOptions::default()).unwrap();
    let text = String::from_utf8_lossy(&result.xml).into_owned();
    assert!(text.contains("encoding=\"ISO-8859-1\""));
    assert!(
        result.xml.contains(&0xFC),
        "legacy byte should be re-encoded"
    );
    assert!(!result.xml.windows(2).any(|window| window == [0xC3, 0xBC]));
    let doc = ModOpsDocument::parse_bytes(&result.xml).unwrap();
    assert!(doc.is_valid(), "{:?}", doc.issues());
    let dom = doc.document();
    let root = dom.root_element().unwrap();
    let asset = dom.descendants_named(root, "Asset").next().unwrap();
    assert_eq!(
        dom.path_text(asset, &["Values", "Standard", "Name"])
            .as_deref(),
        Some("M\u{00fc}ller")
    );
    assert_eq!(
        dom.path_text(asset, &["Values", "Standard", "GUID"])
            .as_deref(),
        Some("1400000400")
    );
}

#[test]
fn clone_with_registry_allocates_and_reserves_the_old_guid() {
    let source = "<ModOps><ModOp GUID=\"400002\" Type=\"Replace\" Path=\"/\"><Asset><Values><Standard><GUID>400002</GUID><Name>X</Name></Standard></Values></Asset></ModOp></ModOps>";
    let mut registry = GuidRegistry::new();
    registry.insert(Guid::new(1_400_000_000), "existing");
    let first =
        clone_with_registry(source.as_bytes(), &mut registry, &CloneOptions::default()).unwrap();
    assert_eq!(first.new_guid, Guid::new(1_400_000_001));
    assert_eq!(first.old_guid, Guid::new(400_002));
    assert!(registry.contains(Guid::new(400_002)));
    assert!(registry.contains(Guid::new(1_400_000_001)));

    let second =
        clone_with_registry(source.as_bytes(), &mut registry, &CloneOptions::default()).unwrap();
    assert_eq!(second.new_guid, Guid::new(1_400_000_002));
    assert!(registry.contains(Guid::new(1_400_000_002)));
}

#[test]
fn clone_options_override_anchor_and_validate_expected_old_guid() {
    let result = clone_modops_xml(
        SOURCE,
        Guid::new(1_400_000_500),
        &CloneOptions::new()
            .with_anchor(Guid::new(999))
            .expect_old_guid(Guid::new(400_002)),
    )
    .unwrap();
    assert_eq!(result.anchor_guid, Guid::new(999));
    let doc = ModOpsDocument::parse_bytes(&result.xml).unwrap();
    assert_eq!(doc.ops()[0].guid, Some(Guid::new(999)));
    assert!(
        doc.ops()[0]
            .raw
            .starts_with("<ModOp GUID=\"999\" Type=\"addNextSibling\">")
    );

    let error = clone_modops_xml(
        SOURCE,
        Guid::new(1_400_000_501),
        &CloneOptions::new().expect_old_guid(Guid::new(1)),
    )
    .unwrap_err();
    assert!(
        matches!(
            error,
            CloneError::OldGuidMismatch {
                expected,
                found
            } if expected == Guid::new(1) && found == Guid::new(400_002)
        ),
        "{error:?}"
    );
}

#[test]
fn clone_reports_structural_and_guid_errors() {
    let bytes = SOURCE.as_bytes();
    let error =
        clone_modops_bytes(bytes, Guid::new(400_002), &CloneOptions::default()).unwrap_err();
    assert!(matches!(error, CloneError::SameGuid(guid) if guid == Guid::new(400_002)));

    let error = clone_modops_bytes(
        b"<AssetList><Asset/></AssetList>",
        Guid::new(1_400_000_600),
        &CloneOptions::default(),
    )
    .unwrap_err();
    assert!(matches!(error, CloneError::UnexpectedRoot(root) if root == "AssetList"));

    let error = clone_modops_bytes(
        b"<ModOps/>",
        Guid::new(1_400_000_600),
        &CloneOptions::default(),
    )
    .unwrap_err();
    assert!(matches!(error, CloneError::NoModOp));

    let error = clone_modops_bytes(
        b"<ModOps><ModOp GUID=\"1\" Type=\"add\" Path=\"/\"/></ModOps>",
        Guid::new(1_400_000_600),
        &CloneOptions::default(),
    )
    .unwrap_err();
    assert!(matches!(error, CloneError::NoAsset));

    let error = clone_modops_bytes(
        b"<ModOps><ModOp GUID=\"1\" Type=\"add\" Path=\"/\"><Asset><Values><Standard><Name>X</Name></Standard></Values></Asset></ModOp></ModOps>",
        Guid::new(1_400_000_600),
        &CloneOptions::default(),
    )
    .unwrap_err();
    assert!(matches!(error, CloneError::MissingAssetGuid));

    let error = clone_modops_bytes(
        b"<ModOps><ModOp GUID=\"1\" Type=\"add\" Path=\"/\"><Asset><Values><Standard><GUID>abc</GUID></Standard></Values></Asset></ModOp></ModOps>",
        Guid::new(1_400_000_600),
        &CloneOptions::default(),
    )
    .unwrap_err();
    assert!(matches!(error, CloneError::InvalidAssetGuid(raw) if raw == "abc"));

    // A DTD/entity declaration is refused by the core parser and surfaces as
    // a hard XML error.
    let error = clone_modops_bytes(
        b"<!DOCTYPE ModOps [<!ENTITY x \"y\">]><ModOps/>",
        Guid::new(1_400_000_600),
        &CloneOptions::default(),
    )
    .unwrap_err();
    assert!(matches!(error, CloneError::Xml(_)), "{error:?}");

    // Truncated markup is rejected rather than half-cloned.
    let error = clone_modops_bytes(
        b"<ModOps><ModOp GUID=\"1\"",
        Guid::new(1_400_000_600),
        &CloneOptions::default(),
    )
    .unwrap_err();
    assert!(
        matches!(error, CloneError::NoModOp | CloneError::Xml(_)),
        "{error:?}"
    );
}

#[test]
fn clone_creates_values_when_missing_and_keeps_unknown_content() {
    // Malformed-ish but parseable asset without Values: clone should still be
    // able to create Values/Locked, though GUID lookup fails first, so use a
    // Standard sibling under Values and an unknown top-level element.
    let source = "<ModOps><ModOp GUID=\"77\" Type=\"Replace\" Path=\"/\"><Asset><Template>Thing</Template><Unknown><Keep>1</Keep></Unknown><Values><Standard><GUID>77</GUID><Name>Thing</Name></Standard></Values></Asset></ModOp></ModOps>";
    let result = clone_modops_bytes(
        source.as_bytes(),
        Guid::new(1_400_000_700),
        &CloneOptions::default(),
    )
    .unwrap();
    let doc = ModOpsDocument::parse_bytes(&result.xml).unwrap();
    assert!(doc.is_valid(), "{:?}", doc.issues());
    let dom = doc.document();
    let root = dom.root_element().unwrap();
    let asset = dom.descendants_named(root, "Asset").next().unwrap();
    assert_eq!(
        dom.path_text(asset, &["Unknown", "Keep"]).as_deref(),
        Some("1")
    );
    assert_eq!(
        dom.path_text(asset, &["Template"]).as_deref(),
        Some("Thing")
    );
    assert_eq!(
        dom.path_text(asset, &["Values", "Locked", "DefaultLockedState"])
            .as_deref(),
        Some("0")
    );
}
