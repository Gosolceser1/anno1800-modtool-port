use std::fs;
use std::path::Path;

use modtool_core::asset_xml::Document;
use modtool_mods::{
    ASSETS_XML_RELATIVE_PATH, AssetWrapOptions, CompileError, CompileOptions, Guid, IssueCode,
    LegacyEditor, MODTOOL_DESC_FILE, MODTOOL_TAG_FILE, ModMetadata, ModOpsDocument, ModOpsFragment,
    WriteOptions, compile_fragments, compile_project, compile_to_mod_folder, wrap_asset_bytes,
    wrap_asset_document, wrap_asset_xml,
};
use tempfile::tempdir;

fn write_file(path: &Path, content: impl AsRef<[u8]>) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, content).unwrap();
}

fn asset(guid: &str, name: &str) -> String {
    format!(
        "<Asset><Template>Product</Template><Values><Standard><GUID>{guid}</GUID><Name>{name}</Name></Standard></Values></Asset>"
    )
}

fn wrapper(guid: &str, name: &str) -> String {
    format!(
        "<ModOps><ModOp GUID=\"{guid}\" Type=\"replace\" Path=\"/\">{}</ModOp></ModOps>\n",
        asset(guid, name)
    )
}

const LEGACY_A: &str = "<?xml version=\"1.0\"?>\n<ModOps>\n  <ModOp GUID=\"10\" Type=\"replace\" Path=\"/\">\n    <Asset>\n      <Template>Product</Template>\n      <Values>\n        <Standard>\n          <GUID>10</GUID>\n          <Name>Legacy</Name>\n        </Standard>\n      </Values>\n    </Asset>\n    <!-- trailing op comment -->\n  </ModOp>\n</ModOps>\n";

#[test]
fn compiles_legacy_multiline_and_compact_fragments_with_markers() {
    let temp = tempdir().unwrap();
    let project = temp.path().join("project");
    write_file(&project.join("a_legacy.xml"), LEGACY_A);
    let compact_b = wrapper("20", "Compact");
    write_file(&project.join("b_compact.xml"), &compact_b);

    let compact_inner = format!(
        "<ModOp GUID=\"20\" Type=\"replace\" Path=\"/\">{}</ModOp>",
        asset("20", "Compact")
    );
    let expected = format!(
        "<?xml version=\"1.0\"?>\n<ModOps>\n<!-- START a_legacy.xml -->\n  <ModOp GUID=\"10\" Type=\"replace\" Path=\"/\">\n    <Asset>\n      <Template>Product</Template>\n      <Values>\n        <Standard>\n          <GUID>10</GUID>\n          <Name>Legacy</Name>\n        </Standard>\n      </Values>\n    </Asset>\n    <!-- trailing op comment -->\n  </ModOp>\n<!-- END a_legacy.xml -->\n<!-- START b_compact.xml -->\n{compact_inner}\n<!-- END b_compact.xml -->\n</ModOps>\n"
    );

    let compiled = compile_project(&project, &CompileOptions::default()).unwrap();
    assert_eq!(compiled.assets_xml, expected);
    assert_eq!(
        compiled
            .fragments
            .iter()
            .map(|fragment| fragment.name.as_str())
            .collect::<Vec<_>>(),
        vec!["a_legacy.xml", "b_compact.xml"]
    );
    assert!(
        compiled
            .fragments
            .iter()
            .all(|fragment| fragment.op_count == 1)
    );
    assert!(compiled.issues.is_empty(), "{:?}", compiled.issues);
    assert!(compiled.skipped.is_empty());
    assert!(compiled.resources.is_empty());
    assert!(compiled.metadata.is_none());
    assert_eq!(compiled.guids_used, vec![Guid::new(10), Guid::new(20)]);

    // The assembled document reparses cleanly and preserves each operation's
    // exact payload (comment, indentation and attributes included).
    let parsed = ModOpsDocument::parse(&compiled.assets_xml).unwrap();
    assert!(parsed.is_valid(), "{:?}", parsed.issues());
    assert_eq!(parsed.ops().len(), 2);
    assert_eq!(parsed.ops()[0].guid, Some(Guid::new(10)));
    assert_eq!(parsed.ops()[1].guid, Some(Guid::new(20)));
    let source_a = ModOpsDocument::parse(LEGACY_A).unwrap();
    let source_b = ModOpsDocument::parse(&compact_b).unwrap();
    assert_eq!(parsed.ops()[0].raw, source_a.ops()[0].raw);
    assert_eq!(parsed.ops()[1].raw, source_b.ops()[0].raw);
    assert_eq!(parsed.standard_guids(), &[Guid::new(10), Guid::new(20)]);

    // The same fragments compiled in memory produce identical output.
    let fragments = [
        ModOpsFragment::new("a_legacy.xml", LEGACY_A),
        ModOpsFragment::new("b_compact.xml", compact_b.clone()),
    ];
    let from_memory = compile_fragments(&fragments, &CompileOptions::default()).unwrap();
    assert_eq!(from_memory.assets_xml, expected);
    assert_eq!(from_memory.guids_used, compiled.guids_used);

    // Caller order is the operation order for compile_fragments.
    let reversed = compile_fragments(
        &[fragments[1].clone(), fragments[0].clone()],
        &CompileOptions::default(),
    )
    .unwrap();
    let reversed_doc = ModOpsDocument::parse(&reversed.assets_xml).unwrap();
    assert_eq!(reversed_doc.ops()[0].guid, Some(Guid::new(20)));
    assert_eq!(reversed_doc.ops()[1].guid, Some(Guid::new(10)));

    // Markers are optional; payloads remain intact.
    let unmarked =
        compile_fragments(&fragments, &CompileOptions::default().without_markers()).unwrap();
    assert!(!unmarked.assets_xml.contains("<!-- START "));
    assert!(!unmarked.assets_xml.contains("<!-- END "));
    let unmarked_doc = ModOpsDocument::parse(&unmarked.assets_xml).unwrap();
    assert!(unmarked_doc.is_valid(), "{:?}", unmarked_doc.issues());
    assert_eq!(unmarked_doc.ops().len(), 2);
    assert_eq!(unmarked_doc.ops()[0].raw, source_a.ops()[0].raw);
    assert_eq!(unmarked_doc.ops()[1].raw, source_b.ops()[0].raw);
}

#[test]
fn recursive_mode_compiles_by_template_projects_and_skips_data_dirs() {
    let temp = tempdir().unwrap();
    let project = temp.path().join("project");
    write_file(
        &project.join("Achievement/400 [B].xml"),
        wrapper("400", "B"),
    );
    write_file(&project.join("Product/10 [A].xml"), wrapper("10", "A"));
    write_file(&project.join("Product/data/Ignored.xml"), "<NotModOps/>");
    write_file(&project.join("data/config/gui/texts_en.xml"), "<Texts/>");
    write_file(&project.join("README.txt"), "not a fragment");

    // Legacy non-recursive PACKMOD scan finds no top-level *.xml.
    let error = compile_project(&project, &CompileOptions::default()).unwrap_err();
    assert!(
        matches!(error, CompileError::NoFragments(ref path) if path == &project),
        "{error:?}"
    );

    let options = CompileOptions::default().recursive();
    let compiled = compile_project(&project, &options).unwrap();
    assert_eq!(
        compiled
            .fragments
            .iter()
            .map(|fragment| fragment.name.as_str())
            .collect::<Vec<_>>(),
        vec!["Achievement/400 [B].xml", "Product/10 [A].xml"]
    );
    let parsed = ModOpsDocument::parse(&compiled.assets_xml).unwrap();
    assert!(parsed.is_valid(), "{:?}", parsed.issues());
    assert_eq!(parsed.ops().len(), 2);
    assert_eq!(parsed.ops()[0].guid, Some(Guid::new(400)));
    assert_eq!(parsed.ops()[1].guid, Some(Guid::new(10)));
    assert!(
        compiled
            .assets_xml
            .contains("<!-- START Achievement/400 [B].xml -->")
    );
    assert!(
        compiled
            .assets_xml
            .contains("<!-- END Product/10 [A].xml -->")
    );
    // Only root data/ is copied; nested Product/data is neither compiled nor copied.
    assert_eq!(compiled.resources.len(), 1);
    assert_eq!(
        compiled.resources[0].relative_path,
        "data/config/gui/texts_en.xml"
    );

    let out = temp.path().join("new_mods").join("RecursiveMod");
    let outcome = compile_to_mod_folder(&project, &out, &options).unwrap();
    assert!(out.join("data/config/gui/texts_en.xml").is_file());
    assert!(!out.join("Product").exists());
    assert!(!out.join("data/Ignored.xml").exists());
    assert_eq!(outcome.written.out_dir, out);
    assert_eq!(outcome.written.files.len(), 2);
    assert!(!outcome.written.replaced_existing);
}

#[test]
fn copies_resources_generates_metadata_and_writes_atomically() {
    let temp = tempdir().unwrap();
    let project = temp.path().join("project");
    write_file(&project.join("100 [Widget].xml"), wrapper("100", "Widget"));
    write_file(
        &project.join("data/config/gui/texts_en.xml"),
        "<Texts><Text>Hi</Text></Texts>",
    );
    write_file(
        &project.join("data/modgraphics/icons/icon_widget.png"),
        [0x89u8, 0x50, 0x4E, 0x47, 0x0D],
    );
    // Stale assets.xml in the project data tree must not survive.
    write_file(
        &project.join(ASSETS_XML_RELATIVE_PATH),
        "<ModOps><ModOp GUID=\"999\" Type=\"Replace\" Path=\"/\"/></ModOps>",
    );

    let metadata = ModMetadata::new("Product").with_description("Hello mod");
    let options = CompileOptions::default().with_metadata(metadata.clone());
    let compiled = compile_project(&project, &options).unwrap();
    assert!(compiled.issues.is_empty(), "{:?}", compiled.issues);
    assert_eq!(compiled.guids_used, vec![Guid::new(100)]);
    assert_eq!(
        compiled
            .resources
            .iter()
            .map(|resource| resource.relative_path.as_str())
            .collect::<Vec<_>>(),
        vec![
            "data/config/gui/texts_en.xml",
            "data/modgraphics/icons/icon_widget.png"
        ]
    );
    assert!(compiled.assets_xml.starts_with(
        "<?xml version=\"1.0\"?>\n<ModOps>\n<!-- ModTool Product -->\n<!-- START 100 [Widget].xml -->\n"
    ));
    let parsed = ModOpsDocument::parse(&compiled.assets_xml).unwrap();
    assert!(parsed.is_valid(), "{:?}", parsed.issues());
    assert_eq!(parsed.ops().len(), 1);
    assert_eq!(parsed.ops()[0].guid, Some(Guid::new(100)));

    let out = temp.path().join("new_mods").join("MyMod");
    let outcome = compile_to_mod_folder(&project, &out, &options).unwrap();
    assert_eq!(outcome.written.out_dir, out);
    assert!(!outcome.written.replaced_existing);
    assert!(outcome.written.leftover_paths.is_empty());
    assert_eq!(
        outcome.written.files,
        vec![
            "data/config/export/main/asset/assets.xml",
            "data/config/gui/texts_en.xml",
            "data/modgraphics/icons/icon_widget.png",
            "modtool.desc",
            "modtool.tag",
        ]
    );
    assert_eq!(
        fs::read_to_string(out.join(ASSETS_XML_RELATIVE_PATH)).unwrap(),
        compiled.assets_xml
    );
    assert_eq!(
        fs::read(out.join("data/modgraphics/icons/icon_widget.png")).unwrap(),
        vec![0x89u8, 0x50, 0x4E, 0x47, 0x0D]
    );
    assert_eq!(
        fs::read_to_string(out.join("data/config/gui/texts_en.xml")).unwrap(),
        "<Texts><Text>Hi</Text></Texts>"
    );
    assert_eq!(
        fs::read_to_string(out.join(MODTOOL_TAG_FILE)).unwrap(),
        "[ModTool]\r\nProduct\r\n\r\nGUIDs used:\r\n100\r\n"
    );
    assert_eq!(
        fs::read_to_string(out.join(MODTOOL_DESC_FILE)).unwrap(),
        "Hello mod"
    );
    // No staging directories leak into the output parent.
    let names: Vec<String> = fs::read_dir(out.parent().unwrap())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, vec!["MyMod".to_string()]);

    // The project directory is only read, never modified.
    assert_eq!(
        fs::read_to_string(project.join(ASSETS_XML_RELATIVE_PATH)).unwrap(),
        "<ModOps><ModOp GUID=\"999\" Type=\"Replace\" Path=\"/\"/></ModOps>"
    );
    assert!(!project.join(MODTOOL_TAG_FILE).exists());

    // Recompiling into a non-empty folder requires an explicit overwrite.
    let error = compile_to_mod_folder(&project, &out, &options).unwrap_err();
    assert!(
        matches!(error, CompileError::OutputExists(ref path) if path == &out),
        "{error:?}"
    );

    // Modify the project: drop the PNG and add a second asset.
    fs::remove_file(project.join("data/modgraphics/icons/icon_widget.png")).unwrap();
    write_file(&project.join("200 [Second].xml"), wrapper("200", "Second"));
    let compiled2 = compile_project(&project, &options).unwrap();
    let overwritten = compiled2
        .write_to_folder_with(&out, &WriteOptions { overwrite: true })
        .unwrap();
    assert!(overwritten.replaced_existing);
    assert!(overwritten.leftover_paths.is_empty());
    assert!(!out.join("data/modgraphics/icons/icon_widget.png").exists());
    assert!(out.join("data/config/gui/texts_en.xml").is_file());
    let reparsed =
        ModOpsDocument::parse(&fs::read_to_string(out.join(ASSETS_XML_RELATIVE_PATH)).unwrap())
            .unwrap();
    assert_eq!(reparsed.ops().len(), 2);
    let names: Vec<String> = fs::read_dir(out.parent().unwrap())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, vec!["MyMod".to_string()]);

    // An existing *empty* output directory is accepted without overwrite.
    let empty_out = temp.path().join("out_empty");
    fs::create_dir_all(&empty_out).unwrap();
    let written = compiled2.write_to_folder(&empty_out).unwrap();
    assert!(!written.replaced_existing);
    assert!(empty_out.join(ASSETS_XML_RELATIVE_PATH).is_file());

    // Wrong output kinds are rejected.
    let file_out = temp.path().join("a_file");
    fs::write(&file_out, "x").unwrap();
    let error = compiled2.write_to_folder(&file_out).unwrap_err();
    assert!(
        matches!(error, CompileError::OutputNotDirectory(ref path) if path == &file_out),
        "{error:?}"
    );
    let error = compiled2.write_to_folder(Path::new("")).unwrap_err();
    assert!(
        matches!(error, CompileError::InvalidOutputPath(_)),
        "{error:?}"
    );
}

fn asset_doc(guid: &str, name: &str) -> String {
    format!(
        "<?xml version=\"1.0\"?>\n<Asset>\n  <Template>Product</Template>\n  <Values>\n    <Standard>\n      <GUID>{guid}</GUID>\n      <Name>{name}</Name>\n    </Standard>\n    <Product>\n      <BasePrice>100</BasePrice>\n    </Product>\n  </Values>\n</Asset>\n"
    )
}

#[test]
fn resources_copy_can_be_disabled() {
    let temp = tempdir().unwrap();
    let project = temp.path().join("project");
    write_file(&project.join("100 [Widget].xml"), wrapper("100", "Widget"));
    write_file(&project.join("data/config/gui/texts_en.xml"), "<Texts/>");
    let options = CompileOptions::default().without_resources();
    let compiled = compile_project(&project, &options).unwrap();
    assert!(compiled.resources.is_empty());
    let out = temp.path().join("out").join("NoResources");
    let written = compiled.write_to_folder(&out).unwrap();
    assert_eq!(
        written.files,
        vec!["data/config/export/main/asset/assets.xml"]
    );
    assert!(out.join(ASSETS_XML_RELATIVE_PATH).is_file());
    assert!(!out.join("data/config/gui/texts_en.xml").exists());
}

#[test]
fn wraps_edited_asset_dom_with_replace_form_and_syncs_guid() {
    let mut doc = Document::parse(&asset_doc("1010192", "OldName")).unwrap();
    let root = doc.root_element().unwrap();
    let name_node = doc
        .find_path(root, &["Values", "Standard", "Name"])
        .unwrap();
    doc.set_text_content(name_node, "NewName").unwrap();

    let wrapped = wrap_asset_document(
        &doc,
        Guid::new(1_010_192),
        &AssetWrapOptions::default().with_author("Tester"),
    )
    .unwrap();
    assert!(wrapped.starts_with(
        "<?xml version=\"1.0\"?>\n<!-- Author: Tester -->\n<ModOps>\n<ModOp GUID='1010192' Type=\"replace\" Path=\"/\">\n<Asset>\n"
    ));
    assert!(wrapped.ends_with("\n</ModOp>\n</ModOps>\n"));
    assert!(wrapped.contains("<Name>NewName</Name>"));
    assert!(!wrapped.contains("OldName"));
    assert!(wrapped.contains("<BasePrice>100</BasePrice>"));

    let parsed = ModOpsDocument::parse(&wrapped).unwrap();
    assert!(parsed.is_valid(), "{:?}", parsed.issues());
    let op = &parsed.ops()[0];
    assert_eq!(op.guid, Some(Guid::new(1_010_192)));
    assert_eq!(op.op_type, "replace");
    assert_eq!(op.path.as_deref(), Some("/"));
    assert_eq!(op.asset_guid(), Some(Guid::new(1_010_192)));
    assert_eq!(op.asset().unwrap().name.as_deref(), Some("NewName"));
    // The caller's DOM keeps the edit made before wrapping (wrapping itself
    // only changes a copy).
    assert!(doc.to_string().contains("<Name>NewName</Name>"));

    // Wrap output is itself a valid project fragment.
    let temp = tempdir().unwrap();
    let project = temp.path().join("project");
    write_file(&project.join("1010192 [NewName].xml"), &wrapped);
    let compiled = compile_project(&project, &CompileOptions::default()).unwrap();
    let compiled_doc = ModOpsDocument::parse(&compiled.assets_xml).unwrap();
    assert!(compiled_doc.is_valid(), "{:?}", compiled_doc.issues());
    assert_eq!(compiled_doc.ops().len(), 1);
    assert_eq!(compiled_doc.ops()[0].raw, op.raw);
    assert_eq!(compiled.guids_used, vec![Guid::new(1_010_192)]);
}

#[test]
fn wrap_uses_legacy_add_next_sibling_for_new_assets_and_clones() {
    // Default SAVEPRODUCT rule: GUID >= 1,400,000,000 → addNextSibling, anchor 114341, no Path.
    let new_asset = asset_doc("1400000123", "Fresh");
    let wrapped = wrap_asset_xml(
        &new_asset,
        Guid::new(1_400_000_123),
        &AssetWrapOptions::default(),
    )
    .unwrap();
    assert!(wrapped.contains("<ModOp GUID='114341' Type=\"addNextSibling\">"));
    assert!(!wrapped.contains("Path="));
    let parsed = ModOpsDocument::parse(&wrapped).unwrap();
    assert!(parsed.is_valid(), "{:?}", parsed.issues());
    let op = &parsed.ops()[0];
    assert_eq!(op.guid, Some(Guid::new(114_341)));
    assert_eq!(op.op_type, "addNextSibling");
    assert_eq!(op.path, None);
    assert_eq!(op.asset_guid(), Some(Guid::new(1_400_000_123)));

    // Per-editor anchors recovered from the save routines.
    for (editor, anchor) in [
        (LegacyEditor::Product, 114_341),
        (LegacyEditor::Farm, 100_451),
        (LegacyEditor::Factory, 100_451),
        (LegacyEditor::Item, 191_388),
        (LegacyEditor::Vehicle, 114_341),
        (LegacyEditor::Public, 114_341),
    ] {
        let options = AssetWrapOptions::for_editor(editor);
        assert_eq!(options.anchor_guid, Guid::new(anchor));
        let wrapped = wrap_asset_xml(&new_asset, Guid::new(1_400_000_123), &options).unwrap();
        let parsed = ModOpsDocument::parse(&wrapped).unwrap();
        assert!(parsed.is_valid());
        assert_eq!(parsed.ops()[0].guid, Some(Guid::new(anchor)), "{editor:?}");
        assert_eq!(parsed.ops()[0].op_type, "addNextSibling");
        assert_eq!(parsed.ops()[0].path, None);
        assert_eq!(parsed.ops()[0].asset_guid(), Some(Guid::new(1_400_000_123)));
    }

    // Clone-style anchor 130248.
    let wrapped_clone = wrap_asset_xml(
        &new_asset,
        Guid::new(1_400_000_124),
        &AssetWrapOptions::add_next_sibling(Guid::new(130_248)),
    )
    .unwrap();
    let parsed = ModOpsDocument::parse(&wrapped_clone).unwrap();
    assert!(parsed.is_valid());
    assert_eq!(parsed.ops()[0].guid, Some(Guid::new(130_248)));
    assert_eq!(parsed.ops()[0].op_type, "addNextSibling");
    assert_eq!(parsed.ops()[0].path, None);

    // Forcing Replace for a mod-range GUID (e.g. overriding another mod's asset).
    let wrapped_replace = wrap_asset_xml(
        &new_asset,
        Guid::new(1_400_000_125),
        &AssetWrapOptions::replace(),
    )
    .unwrap();
    let parsed = ModOpsDocument::parse(&wrapped_replace).unwrap();
    assert_eq!(parsed.ops()[0].guid, Some(Guid::new(1_400_000_125)));
    assert_eq!(parsed.ops()[0].op_type, "replace");
    assert_eq!(parsed.ops()[0].path.as_deref(), Some("/"));
    assert_eq!(parsed.ops()[0].asset_guid(), Some(Guid::new(1_400_000_125)));
}

#[test]
fn wrap_supports_rewrapping_modops_documents_and_syncing_guid() {
    let asset_body = asset_doc("1400000123", "Fresh");
    let old_wrapper = format!(
        "<ModOps><ModOp GUID=\"999\" Type=\"replace\" Path=\"/\">{}</ModOp></ModOps>",
        asset_body
            .trim_start_matches("<?xml version=\"1.0\"?>\n")
            .trim_end_matches('\n')
    );
    let wrapped = wrap_asset_xml(
        &old_wrapper,
        Guid::new(1_400_000_123),
        &AssetWrapOptions::default(),
    )
    .unwrap();
    assert!(wrapped.contains("<ModOp GUID='114341' Type=\"addNextSibling\">"));
    let parsed = ModOpsDocument::parse(&wrapped).unwrap();
    assert!(parsed.is_valid(), "{:?}", parsed.issues());
    assert_eq!(parsed.ops().len(), 1);
    assert_eq!(parsed.ops()[0].asset_guid(), Some(Guid::new(1_400_000_123)));
    assert_eq!(
        parsed.ops()[0].asset().unwrap().name.as_deref(),
        Some("Fresh")
    );

    // The caller-supplied GUID is authoritative: a mismatching asset GUID is
    // synchronised, mirroring SAVEPRODUCT's _XMLREPLACE(Standard, GUID, $GUID).
    let wrapped_sync = wrap_asset_xml(
        &asset_doc("5", "Old"),
        Guid::new(6),
        &AssetWrapOptions::default(),
    )
    .unwrap();
    let parsed = ModOpsDocument::parse(&wrapped_sync).unwrap();
    assert!(parsed.is_valid(), "{:?}", parsed.issues());
    assert_eq!(parsed.ops()[0].guid, Some(Guid::new(6)));
    assert_eq!(parsed.ops()[0].op_type, "replace");
    assert_eq!(parsed.ops()[0].asset_guid(), Some(Guid::new(6)));
    assert!(wrapped_sync.contains("<GUID>6</GUID>"));
    assert!(!wrapped_sync.contains("<GUID>5</GUID>"));

    // Custom path is attribute-escaped and still parses back to the same value.
    let wrapped_path = wrap_asset_xml(
        &asset_doc("7", "Path"),
        Guid::new(7),
        &AssetWrapOptions {
            path: "/Values/A&B".to_owned(),
            ..AssetWrapOptions::replace()
        },
    )
    .unwrap();
    assert!(wrapped_path.contains("Path=\"/Values/A&amp;B\""));
    let parsed = ModOpsDocument::parse(&wrapped_path).unwrap();
    assert_eq!(parsed.ops()[0].path.as_deref(), Some("/Values/A&B"));

    // No declaration when requested.
    let bare = wrap_asset_xml(
        &asset_doc("8", "Bare"),
        Guid::new(8),
        &AssetWrapOptions::default().without_declaration(),
    )
    .unwrap();
    assert!(bare.starts_with("<ModOps>\n<ModOp GUID='8' Type=\"replace\" Path=\"/\">\n"));
}

#[test]
fn wrap_handles_utf8_text_and_legacy_encoded_bytes() {
    // A UTF-8 Rust string that still declares ISO-8859-1 must not be mangled.
    let declared = "<?xml version=\"1.0\" encoding=\"ISO-8859-1\"?><Asset><Template>Product</Template><Values><Standard><GUID>1400000200</GUID><Name>M\u{00fc}ller</Name></Standard></Values></Asset>";
    let wrapped = wrap_asset_xml(
        declared,
        Guid::new(1_400_000_200),
        &AssetWrapOptions::default(),
    )
    .unwrap();
    assert!(wrapped.contains("M\u{00fc}ller"));
    let parsed = ModOpsDocument::parse(&wrapped).unwrap();
    assert!(parsed.is_valid(), "{:?}", parsed.issues());
    assert_eq!(
        parsed.ops()[0].asset().unwrap().name.as_deref(),
        Some("M\u{00fc}ller")
    );

    // Raw Windows-1252 bytes are decoded, and the new wrapper is UTF-8.
    let mut bytes: Vec<u8> = Vec::new();
    bytes.extend_from_slice(b"<?xml version=\"1.0\" encoding=\"ISO-8859-1\"?><Asset><Template>Product</Template><Values><Standard><GUID>1400000201</GUID><Name>M");
    bytes.push(0xFC);
    bytes.extend_from_slice(b"ller</Name></Standard></Values></Asset>");
    let wrapped = wrap_asset_bytes(
        &bytes,
        Guid::new(1_400_000_201),
        &AssetWrapOptions::default(),
    )
    .unwrap();
    assert!(wrapped.contains("M\u{00fc}ller"));
    let parsed = ModOpsDocument::parse(&wrapped).unwrap();
    assert!(parsed.is_valid(), "{:?}", parsed.issues());
    assert_eq!(parsed.ops()[0].asset_guid(), Some(Guid::new(1_400_000_201)));
    assert_eq!(
        parsed.ops()[0].asset().unwrap().name.as_deref(),
        Some("M\u{00fc}ller")
    );
}

#[test]
fn wrap_reports_errors_for_bad_inputs() {
    let guid = Guid::new(1_400_000_300);
    let error = wrap_asset_xml(
        "<AssetList><Asset/></AssetList>",
        guid,
        &AssetWrapOptions::default(),
    )
    .unwrap_err();
    assert!(
        matches!(error, CompileError::WrapUnsupportedRoot(ref root) if root == "AssetList"),
        "{error:?}"
    );
    let error = wrap_asset_xml("", guid, &AssetWrapOptions::default()).unwrap_err();
    assert!(
        matches!(error, CompileError::WrapUnsupportedRoot(ref root) if root == "(none)"),
        "{error:?}"
    );
    let error = wrap_asset_xml("<ModOps/>", guid, &AssetWrapOptions::default()).unwrap_err();
    assert!(matches!(error, CompileError::WrapNoAsset(_)), "{error:?}");
    let error = wrap_asset_xml(
        "<Asset><Template>Product</Template></Asset>",
        guid,
        &AssetWrapOptions::default(),
    )
    .unwrap_err();
    assert!(
        matches!(error, CompileError::WrapMissingAssetGuid),
        "{error:?}"
    );
    let error = wrap_asset_xml(
        &asset_doc("1400000300", "X"),
        Guid::new(1_400_000_300),
        &AssetWrapOptions::default().with_author("Bad--Author"),
    )
    .unwrap_err();
    assert!(
        matches!(error, CompileError::InvalidComment(_)),
        "{error:?}"
    );
    let error = wrap_asset_xml(
        &asset_doc("1400000300", "X"),
        Guid::new(1_400_000_300),
        &AssetWrapOptions::default().with_author("Line\nBreak"),
    )
    .unwrap_err();
    assert!(
        matches!(error, CompileError::InvalidComment(_)),
        "{error:?}"
    );
}

#[test]
fn invalid_fragments_fail_or_skip_with_structured_issues() {
    let temp = tempdir().unwrap();
    let project = temp.path().join("project");
    write_file(
        &project.join("bad.xml"),
        "<ModOps><ModOp GUID=\"1\" Path=\"/\"/></ModOps>",
    );
    write_file(&project.join("good.xml"), wrapper("2", "Good"));

    let error = compile_project(&project, &CompileOptions::default()).unwrap_err();
    match error {
        CompileError::InvalidFragment { fragment, issues } => {
            assert_eq!(fragment, "bad.xml");
            assert!(
                issues
                    .iter()
                    .any(|issue| issue.code == IssueCode::MissingType && issue.is_error())
            );
        }
        other => panic!("unexpected error: {other:?}"),
    }

    let compiled = compile_project(
        &project,
        &CompileOptions::default().skip_invalid_fragments(),
    )
    .unwrap();
    assert_eq!(compiled.fragments.len(), 1);
    assert_eq!(compiled.fragments[0].name, "good.xml");
    assert_eq!(compiled.skipped.len(), 1);
    assert_eq!(compiled.skipped[0].name, "bad.xml");
    assert!(
        compiled.skipped[0]
            .issues
            .iter()
            .any(|issue| issue.code == IssueCode::MissingType)
    );
    assert!(compiled.issues.is_empty());
    let parsed = ModOpsDocument::parse(&compiled.assets_xml).unwrap();
    assert!(parsed.is_valid());
    assert_eq!(parsed.ops().len(), 1);
    assert_eq!(parsed.ops()[0].guid, Some(Guid::new(2)));

    // When every fragment is skipped, nothing is compiled.
    let only_bad = temp.path().join("only_bad");
    write_file(
        &only_bad.join("bad.xml"),
        "<ModOps><ModOp GUID=\"1\" Path=\"/\"/></ModOps>",
    );
    let error = compile_project(
        &only_bad,
        &CompileOptions::default().skip_invalid_fragments(),
    )
    .unwrap_err();
    assert!(
        matches!(error, CompileError::NoUsableFragments),
        "{error:?}"
    );

    // Non-ModOps roots and fatal XML errors are reported per fragment.
    let foreign = temp.path().join("foreign");
    write_file(&foreign.join("assets.xml"), "<AssetList/>");
    let error = compile_project(&foreign, &CompileOptions::default()).unwrap_err();
    match error {
        CompileError::InvalidFragment { fragment, issues } => {
            assert_eq!(fragment, "assets.xml");
            assert!(
                issues
                    .iter()
                    .any(|issue| issue.code == IssueCode::UnexpectedRoot && issue.is_error())
            );
        }
        other => panic!("unexpected error: {other:?}"),
    }

    let dtd = temp.path().join("dtd");
    write_file(
        &dtd.join("evil.xml"),
        "<!DOCTYPE ModOps [<!ENTITY x \"y\">]><ModOps/>",
    );
    match compile_project(&dtd, &CompileOptions::default()).unwrap_err() {
        CompileError::InvalidFragment { fragment, issues } => {
            assert_eq!(fragment, "evil.xml");
            assert!(issues.iter().any(|issue| issue.code == IssueCode::Xml));
        }
        other => panic!("unexpected error: {other:?}"),
    }

    // In-memory fragments report malformed XML the same way.
    let error = compile_fragments(
        &[ModOpsFragment::new(
            "broken.xml",
            "<ModOps><ModOp GUID=\"1\" Type=\"add\" Path=\"/\">",
        )],
        &CompileOptions::default(),
    )
    .unwrap_err();
    assert!(
        matches!(error, CompileError::InvalidFragment { .. }),
        "{error:?}"
    );
    let error = compile_fragments(&[], &CompileOptions::default()).unwrap_err();
    assert!(
        matches!(error, CompileError::NoUsableFragments),
        "{error:?}"
    );
}

#[test]
fn duplicate_guids_are_warned_without_blocking_compilation() {
    let dup = wrapper("1400000001", "Dup");
    let compiled = compile_fragments(
        &[
            ModOpsFragment::new("a.xml", dup.clone()),
            ModOpsFragment::new("b.xml", dup.clone()),
        ],
        &CompileOptions::default(),
    )
    .unwrap();
    assert!(compiled.skipped.is_empty());
    let duplicates: Vec<_> = compiled
        .issues
        .iter()
        .filter(|issue| issue.issue.code == IssueCode::DuplicateGuid)
        .collect();
    assert_eq!(duplicates.len(), 1, "{:?}", compiled.issues);
    assert_eq!(duplicates[0].source, "a.xml");
    assert_eq!(
        duplicates[0].issue.severity,
        modtool_mods::Severity::Warning
    );
    assert!(duplicates[0].issue.message.contains("1400000001"));
    assert!(duplicates[0].issue.message.contains("a.xml"));
    assert!(duplicates[0].issue.message.contains("b.xml"));
    let parsed = ModOpsDocument::parse(&compiled.assets_xml).unwrap();
    assert!(parsed.is_valid(), "{:?}", parsed.issues());
    assert_eq!(parsed.ops().len(), 2);

    // Within a single fragment the document validator reports the duplicate.
    let within = "<ModOps>\
        <ModOp GUID=\"1400000002\" Type=\"replace\" Path=\"/\"><Asset><Values><Standard><GUID>1400000002</GUID></Standard></Values></Asset></ModOp>\
        <ModOp GUID=\"1400000002\" Type=\"replace\" Path=\"/\"><Asset><Values><Standard><GUID>1400000002</GUID></Standard></Values></Asset></ModOp>\
        </ModOps>";
    let compiled = compile_fragments(
        &[ModOpsFragment::new("dup.xml", within)],
        &CompileOptions::default(),
    )
    .unwrap();
    let duplicates: Vec<_> = compiled
        .issues
        .iter()
        .filter(|issue| issue.issue.code == IssueCode::DuplicateGuid)
        .collect();
    assert_eq!(duplicates.len(), 1, "{:?}", compiled.issues);
    assert_eq!(duplicates[0].source, "dup.xml");
    assert!(duplicates[0].issue.message.contains("1400000002"));
    assert!(
        !duplicates[0].issue.message.contains("dup.xml (ModOp"),
        "within-file warnings keep validator wording"
    );
}

#[test]
fn marker_hostile_names_and_bad_projects_are_rejected() {
    let fragment = ModOpsFragment::new("a--b.xml", wrapper("1", "Dash"));
    let error =
        compile_fragments(std::slice::from_ref(&fragment), &CompileOptions::default()).unwrap_err();
    assert!(
        matches!(error, CompileError::UnsafeEntry { .. }),
        "{error:?}"
    );
    // Without markers the comment restriction does not apply.
    let compiled =
        compile_fragments(&[fragment], &CompileOptions::default().without_markers()).unwrap();
    let parsed = ModOpsDocument::parse(&compiled.assets_xml).unwrap();
    assert!(parsed.is_valid());
    assert_eq!(parsed.ops().len(), 1);

    // Traversal-like fragment names are rejected in memory.
    let error = compile_fragments(
        &[ModOpsFragment::new("../evil.xml", wrapper("1", "X"))],
        &CompileOptions::default(),
    )
    .unwrap_err();
    assert!(
        matches!(error, CompileError::UnsafeEntry { .. }),
        "{error:?}"
    );

    let temp = tempdir().unwrap();
    let missing = temp.path().join("does-not-exist");
    let error = compile_project(&missing, &CompileOptions::default()).unwrap_err();
    assert!(
        matches!(error, CompileError::ProjectMissing(ref path) if path == &missing),
        "{error:?}"
    );
    let not_dir = temp.path().join("file.txt");
    fs::write(&not_dir, "x").unwrap();
    let error = compile_project(&not_dir, &CompileOptions::default()).unwrap_err();
    assert!(
        matches!(error, CompileError::ProjectNotDirectory(ref path) if path == &not_dir),
        "{error:?}"
    );
    let empty = temp.path().join("empty");
    fs::create_dir_all(&empty).unwrap();
    let error = compile_project(&empty, &CompileOptions::default()).unwrap_err();
    assert!(
        matches!(error, CompileError::NoFragments(ref path) if path == &empty),
        "{error:?}"
    );

    // Invalid metadata is rejected before any work is done.
    for metadata in [
        ModMetadata::new(""),
        ModMetadata::new("   "),
        ModMetadata::new("Bad\nType"),
        ModMetadata::new("Bad--Type"),
    ] {
        let project = temp.path().join("meta_project");
        write_file(&project.join("a.xml"), wrapper("1", "A"));
        let error = compile_project(
            &project,
            &CompileOptions::default().with_metadata(metadata.clone()),
        )
        .unwrap_err();
        assert!(
            matches!(error, CompileError::Metadata(_)),
            "metadata {metadata:?}: {error:?}"
        );
    }
}

#[cfg(windows)]
#[test]
fn junctions_in_project_resources_are_rejected() {
    use std::os::windows::process::CommandExt;

    let temp = tempdir().unwrap();
    let project = temp.path().join("project");
    write_file(&project.join("100 [Widget].xml"), wrapper("100", "Widget"));
    let outside = temp.path().join("outside");
    write_file(&outside.join("secret.txt"), "secret");
    let link = project.join("data/linked_dir");
    fs::create_dir_all(project.join("data")).unwrap();
    let output = std::process::Command::new("cmd")
        .raw_arg(format!(
            "/C mklink /J \"{}\" \"{}\"",
            link.display(),
            outside.display()
        ))
        .output();
    if !matches!(&output, Ok(output) if output.status.success()) {
        eprintln!("skipping project junction test: cannot create a junction");
        return;
    }
    let error = compile_project(&project, &CompileOptions::default()).unwrap_err();
    assert!(
        matches!(error, CompileError::UnsafeEntry { ref path, .. } if path == "data/linked_dir"),
        "{error:?}"
    );
    let out = temp.path().join("out");
    assert!(!out.exists());
    assert!(outside.join("secret.txt").is_file());
    let _ = fs::remove_dir(&link);
}

#[test]
fn metadata_comment_is_only_added_once_and_respects_existing_comments() {
    // A fragment that already carries a ModTool comment suppresses insertion.
    let fragment = "<ModOps>\n<!-- ModTool Old -->\n<ModOp GUID=\"1\" Type=\"replace\" Path=\"/\"><Asset><Values><Standard><GUID>1</GUID><Name>A</Name></Standard></Values></Asset></ModOp>\n</ModOps>\n";
    let compiled = compile_fragments(
        &[ModOpsFragment::new("a.xml", fragment)],
        &CompileOptions::default().with_metadata(ModMetadata::new("Product")),
    )
    .unwrap();
    assert_eq!(compiled.assets_xml.matches("<!-- ModTool ").count(), 1);
    assert!(compiled.assets_xml.contains("<!-- ModTool Old -->"));
    assert!(!compiled.assets_xml.contains("<!-- ModTool Product -->"));
    let parsed = ModOpsDocument::parse(&compiled.assets_xml).unwrap();
    assert!(parsed.is_valid());

    // Without a pre-existing comment, metadata inserts the tag comment right
    // after <ModOps>, on its own line, before the markers.
    let compiled = compile_fragments(
        &[ModOpsFragment::new("a.xml", wrapper("1", "A"))],
        &CompileOptions::default().with_metadata(ModMetadata::new("Custom Type")),
    )
    .unwrap();
    assert!(compiled.assets_xml.starts_with(
        "<?xml version=\"1.0\"?>\n<ModOps>\n<!-- ModTool Custom Type -->\n<!-- START a.xml -->\n"
    ));
    assert_eq!(compiled.assets_xml.matches("<!-- ModTool ").count(), 1);
    let parsed = ModOpsDocument::parse(&compiled.assets_xml).unwrap();
    assert!(parsed.is_valid(), "{:?}", parsed.issues());
    assert_eq!(parsed.ops().len(), 1);
}
