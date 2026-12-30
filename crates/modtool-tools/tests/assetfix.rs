//! Tests for the AssetFix port.

mod support;

use std::collections::HashMap;
use std::fs;

use modtool_core::asset_xml::Document;
use modtool_tools::assetfix::{
    ASSETFIX_LONG_HELP, ASSETFIX_SHORT_HELP, AssetFix, AssetFixLanguage, AssetFixLayout,
    AssetFixOutcome, AssetFixRequest, calc_z, calc_z_string, find_all_nodes, format_xml,
    is_fixlist_template, read_dictionary, read_properties, translate,
};
use modtool_tools::common::{ToolsError, read_translator};
use support::{
    BASE_NON_FIXLIST, PARTIAL_DERIVED, PARTIAL_GUILDHOUSE, PARTIAL_UNKNOWN, Workspace,
    assetfix_workspace, retail_asset_dir, retail_texts_path,
};

fn request(
    partial: &std::path::Path,
    target: &std::path::Path,
    language: AssetFixLanguage,
) -> AssetFixRequest {
    AssetFixRequest::new(partial, target, language)
}

#[test]
fn fixlist_merge_applies_template_properties_defaults_values_comments_and_ingredients() {
    let (workspace, engine) = assetfix_workspace();
    let partial = workspace.write("work/partial.xml", PARTIAL_GUILDHOUSE);
    let target = workspace.path("work/result.xml");
    let mut req = request(&partial, &target, AssetFixLanguage::Named("english".into()));
    req.comments = true;
    let report = engine.run_main(&req).unwrap();

    assert_eq!(report.template, "Guildhouse");
    assert_eq!(report.guid, "1001");
    assert_eq!(report.used_templates_lines, Some(3));
    assert_eq!(report.translator_entries, 7);
    // ReadProperties collects every element whose InnerText is "0": the
    // InfoDescription and Text leaves plus TextPool (whose only descendant
    // text is "0"), exactly like C# SelectNodes("//*").
    assert_eq!(report.property_names, 3);
    assert!(report.base_fix.is_none());
    let merge = report.template_merge.as_ref().expect("fixlist merge");
    assert!(merge.properties_found);
    assert_eq!(merge.template_children_imported, 4);
    assert_eq!(merge.defaults_imported, 2);
    assert_eq!(merge.fix.vector_elements_removed, 2);
    assert_eq!(report.format.comments_inserted, 1);
    assert_eq!(report.format.ingredients_added, 2);
    assert_eq!(report.format.template.as_deref(), Some("Guildhouse"));
    assert!(report.target_written);
    assert!(report.warnings.is_empty(), "{:?}", report.warnings);

    let output = workspace.read("work/result.xml");
    // Wrapper and GUID attribute from the base //Standard/GUID.
    assert!(output.starts_with("<ModOps>\r\n  <ModOp GUID=\"1001\" Type=\"Replace\" Path=\"/\">"));
    assert!(output.contains("<Template>Guildhouse</Template>"));
    // Values copied from the partial asset replace template defaults.
    assert!(output.contains("<GUID>1001</GUID>"));
    assert!(output.contains("<Name>guild_origin</Name>"));
    assert!(output.contains("<InfoDescription>900001</InfoDescription>"));
    assert!(output.contains("<Version>custom</Version>"));
    // Missing DefaultValues children were added; existing template properties kept.
    assert!(output.contains("<BuildNumber>99</BuildNumber>"));
    assert!(output.contains("<Extra>extra-default</Extra>"));
    assert!(output.contains("<Bar>original-bar</Bar>"));
    assert!(output.contains("<OnlyTemplate>from-template</OnlyTemplate>"));
    // Scalar-only copy: source Bar attributes are dropped, template Empty stays.
    assert!(!output.contains("drop-me"));
    assert!(output.contains("<Empty />"));
    // VectorElements removed after the merge; no leftover from partial.
    assert!(!output.contains("VectorElement"));
    // Localized comment uses C# sanitization ("Hello -- World!" -> "Hello - World").
    assert!(output.contains("<!-- Hello - World -->"), "{output}");
    // Default ingredient GUIDs for non-Africa regions.
    assert!(output.contains("<Ingredient>1010017</Ingredient>"));
    assert!(output.contains("<Ingredient>1010196</Ingredient>"));
    // CRLF, no XML declaration, no trailing newline.
    assert!(output.contains("\r\n"));
    assert!(!output.contains("<?xml"));
    assert!(!output.ends_with('\n'));
}

#[test]
fn base_asset_guid_dependency_is_merged_and_formatted_without_fixlist() {
    let (workspace, engine) = assetfix_workspace();
    workspace.write("EditorFiles/_tAll/1001 [base_guild].xml", BASE_NON_FIXLIST);
    let partial = workspace.write("work/partial.xml", PARTIAL_DERIVED);
    let target = workspace.path("work/result.xml");
    let mut req = request(&partial, &target, AssetFixLanguage::Named("english".into()));
    req.comments = true;
    let report = engine.run_main(&req).unwrap();

    assert_eq!(report.template, "NotInFixlistBase");
    assert_eq!(report.guid, "2002");
    let base = report.base_fix.as_ref().expect("base merge");
    assert_eq!(base.base_guid, "1001");
    assert_eq!(base.matched_files, 1);
    assert_eq!(
        base.base_file,
        workspace.path("EditorFiles/_tAll/1001 [base_guild].xml")
    );
    assert!(report.template_merge.is_none());
    assert_eq!(report.format.comments_inserted, 1);
    assert!(report.target_written);

    let output = workspace.read("work/result.xml");
    assert!(output.contains("<Template>NotInFixlistBase</Template>"));
    // Partial scalar values replaced the base values.
    assert!(output.contains("<GUID>2002</GUID>"));
    assert!(output.contains("<Name>derived_name</Name>"));
    assert!(output.contains("<InfoDescription>900003</InfoDescription>"));
    assert!(output.contains("<!-- abcd -->"));
    assert!(output.contains("<Bar>derived-bar</Bar>"));
    // Base-only value survives the merge.
    assert!(output.contains("<Keep>base-keep</Keep>"));
    // The ModOp GUID attribute was rewritten from the merged Standard/GUID.
    assert!(output.contains("<ModOp GUID=\"2002\" Type=\"Replace\" Path=\"/\">"));
}

#[test]
fn africa_region_selects_africa_ingredient_guids_and_keeps_existing_ingredients() {
    let (workspace, engine) = assetfix_workspace();
    let partial = workspace.write(
        "work/africa.xml",
        "<ModOps><ModOp GUID=\"5005\" Type=\"Replace\" Path=\"/\"><Asset><Template>Guildhouse</Template><Values><Standard><GUID>5005</GUID><Name>africa_asset</Name></Standard><Building><AssociatedRegions>Africa</AssociatedRegions><Cost><Costs><Item><Amount>1</Amount><VectorElement>v1</VectorElement></Item><Item><Amount>2</Amount><VectorElement>v2</VectorElement></Item><Item><Amount>3</Amount><Ingredient>999</Ingredient><VectorElement>v3</VectorElement></Item></Costs></Cost></Building></Values></Asset></ModOp></ModOps>",
    );
    let target = workspace.path("work/africa_out.xml");
    let req = request(&partial, &target, AssetFixLanguage::None);
    let report = engine.run_main(&req).unwrap();
    assert_eq!(report.format.ingredients_added, 2);
    assert_eq!(report.format.vector_elements_removed, 0);
    let output = workspace.read("work/africa_out.xml");
    // Africa cost GUIDs (AssetFix 746: 1010017, 114356, 114402, ...).
    assert!(output.contains("<Ingredient>1010017</Ingredient>"));
    assert!(output.contains("<Ingredient>114356</Ingredient>"));
    // Existing Ingredient 999 is preserved; no duplicate Ingredient appended.
    assert!(output.contains("<Ingredient>999</Ingredient>"));
    assert_eq!(output.matches("<Ingredient>").count(), 3);
    assert!(!output.contains("VectorElement"));
}

#[test]
fn non_fixlist_asset_without_base_is_a_structured_error_and_never_formats_a_wrong_target() {
    let (workspace, engine) = assetfix_workspace();
    let partial = workspace.write("work/partial.xml", PARTIAL_UNKNOWN);
    let target = workspace.write("work/result.xml", "<Unrelated>PREEXISTING</Unrelated>");
    let mut req = request(&partial, &target, AssetFixLanguage::None);
    req.overwrite = true;
    let error = engine.run_main(&req).unwrap_err();
    match error {
        ToolsError::NoMergePath { template, .. } => assert_eq!(template, "UnknownTemplate"),
        other => panic!("expected NoMergePath, got {other:?}"),
    }
    // The pre-existing target must not be formatted (C# would have done so).
    assert_eq!(
        workspace.read("work/result.xml"),
        "<Unrelated>PREEXISTING</Unrelated>"
    );

    // Without -y an existing target is refused before any work.
    let mut req = request(&partial, &target, AssetFixLanguage::None);
    req.overwrite = false;
    let error = engine.run_main(&req).unwrap_err();
    assert!(matches!(error, ToolsError::OutputExists(_)), "{error:?}");
    assert_eq!(
        workspace.read("work/result.xml"),
        "<Unrelated>PREEXISTING</Unrelated>"
    );
}

#[test]
fn overwrite_flag_and_input_overlap_are_enforced() {
    let (workspace, engine) = assetfix_workspace();
    let partial = workspace.write("work/partial.xml", PARTIAL_GUILDHOUSE);
    let target = workspace.path("work/result.xml");
    let req = request(&partial, &target, AssetFixLanguage::None);
    engine.run_main(&req).unwrap();
    let first = workspace.read("work/result.xml");

    // Second run without -y refuses to overwrite.
    let error = engine.run_main(&req).unwrap_err();
    assert!(matches!(error, ToolsError::OutputExists(_)), "{error:?}");
    assert_eq!(workspace.read("work/result.xml"), first);

    // With overwrite (-y) it replaces the target.
    let mut req = request(&partial, &target, AssetFixLanguage::None);
    req.overwrite = true;
    engine.run_main(&req).unwrap();
    assert_eq!(workspace.read("work/result.xml"), first);

    // Target equal to the partial asset is always refused.
    let mut req = request(&partial, &partial, AssetFixLanguage::None);
    req.overwrite = true;
    let error = engine.run_main(&req).unwrap_err();
    assert!(matches!(error, ToolsError::UnsafePath(_)), "{error:?}");
    assert_eq!(workspace.read("work/partial.xml"), PARTIAL_GUILDHOUSE);

    // Target equal to a source resource is refused.
    let properties = workspace.path("source_xml/properties.xml");
    let mut req = request(&partial, &properties, AssetFixLanguage::None);
    req.overwrite = true;
    let error = engine.run_main(&req).unwrap_err();
    assert!(matches!(error, ToolsError::UnsafePath(_)), "{error:?}");
}

#[test]
fn language_none_disables_translation_and_missing_dictionary_is_an_error() {
    let (workspace, engine) = assetfix_workspace();
    let partial = workspace.write("work/partial.xml", PARTIAL_GUILDHOUSE);
    let target = workspace.path("work/none.xml");
    fs::remove_file(workspace.path("source_xml/texts_english.xml")).unwrap();

    // -none really disables localization (C# always tried texts_none.xml).
    let mut req = request(&partial, &target, AssetFixLanguage::None);
    req.comments = true;
    let report = engine.run_main(&req).unwrap();
    assert_eq!(report.translator_entries, 0);
    assert_eq!(report.format.comments_inserted, 0);
    assert!(!workspace.read("work/none.xml").contains("<!--"));

    // A named language with a missing dictionary errors before producing output.
    let target2 = workspace.path("work/missing_lang.xml");
    let req = request(
        &partial,
        &target2,
        AssetFixLanguage::Named("english".into()),
    );
    let error = engine.run_main(&req).unwrap_err();
    match error {
        ToolsError::MissingInput(path) => assert!(path.ends_with("texts_english.xml")),
        other => panic!("expected MissingInput, got {other:?}"),
    }
    assert!(!target2.exists());

    // An explicit texts file works just like the named spelling.
    let texts = workspace.path("source_xml/texts_german.xml");
    let target3 = workspace.path("work/explicit.xml");
    let mut req = request(&partial, &target3, AssetFixLanguage::File(texts));
    req.comments = true;
    let report = engine.run_main(&req).unwrap();
    assert_eq!(report.translator_entries, 7);
    assert_eq!(report.format.comments_inserted, 1);
    assert!(
        workspace
            .read("work/explicit.xml")
            .contains("<!-- Hello - World -->")
    );
}

#[test]
fn used_templates_editor_dir_and_lookup_edge_cases_are_reported() {
    let (workspace, engine) = assetfix_workspace();
    let partial = workspace.write("work/partial.xml", PARTIAL_GUILDHOUSE);

    // used_templates configured but missing: C# File.ReadAllLines would throw.
    fs::remove_file(workspace.path("res/used_templates.txt")).unwrap();
    let target = workspace.path("work/a.xml");
    let req = request(&partial, &target, AssetFixLanguage::None);
    let error = engine.run_main(&req).unwrap_err();
    match error {
        ToolsError::MissingInput(path) => assert!(path.ends_with("used_templates.txt")),
        other => panic!("expected MissingInput, got {other:?}"),
    }

    // Not configured: succeeds, reports the dead read as a warning.
    let mut layout = engine.layout().clone();
    layout.used_templates_path = None;
    let engine_no_used = AssetFix::new(layout);
    let report = engine_no_used.run_main(&req).unwrap();
    assert_eq!(report.used_templates_lines, None);
    assert!(
        report
            .warnings
            .iter()
            .any(|warning| warning.contains("used_templates"))
    );
    assert!(target.exists());

    // BaseAssetGUID with no editor_files_dir configured: warning, then no merge path.
    let (workspace2, engine2) = assetfix_workspace();
    workspace2.write("EditorFiles/_tAll/1001 [base_guild].xml", BASE_NON_FIXLIST);
    let derived = workspace2.write("work/derived.xml", PARTIAL_DERIVED);
    let target2 = workspace2.path("work/out.xml");
    let mut layout = engine2.layout().clone();
    layout.editor_files_dir = None;
    let engine_no_editor = AssetFix::new(layout);
    let error = engine_no_editor
        .run_main(&request(&derived, &target2, AssetFixLanguage::None))
        .unwrap_err();
    assert!(matches!(error, ToolsError::NoMergePath { .. }), "{error:?}");
    assert!(!target2.exists());

    // editor_files_dir configured but _tAll missing: structured MissingDirectory.
    let mut layout = engine2.layout().clone();
    fs::remove_dir_all(workspace2.path("EditorFiles/_tAll")).unwrap();
    layout.editor_files_dir = Some(workspace2.path("EditorFiles"));
    let engine_missing_tall = AssetFix::new(layout);
    let error = engine_missing_tall
        .run_main(&request(&derived, &target2, AssetFixLanguage::None))
        .unwrap_err();
    assert!(
        matches!(error, ToolsError::MissingDirectory(_)),
        "{error:?}"
    );

    // _tAll present but no matching base file: warning and NoMergePath.
    let (workspace3, engine3) = assetfix_workspace();
    let derived = workspace3.write("work/derived.xml", PARTIAL_DERIVED);
    let target3 = workspace3.path("work/out.xml");
    let error = engine3
        .run_main(&request(&derived, &target3, AssetFixLanguage::None))
        .unwrap_err();
    assert!(matches!(error, ToolsError::NoMergePath { .. }), "{error:?}");

    // Multiple matching base files: deterministic sorted first match + warning.
    let (workspace4, engine4) = assetfix_workspace();
    workspace4.write("EditorFiles/_tAll/1001 [zeta].xml", BASE_NON_FIXLIST);
    workspace4.write("EditorFiles/_tAll/1001 [alpha].xml", BASE_NON_FIXLIST);
    let derived = workspace4.write("work/derived.xml", PARTIAL_DERIVED);
    let target4 = workspace4.path("work/out.xml");
    let report = engine4
        .run_main(&request(&derived, &target4, AssetFixLanguage::None))
        .unwrap();
    let base = report.base_fix.unwrap();
    assert_eq!(base.matched_files, 2);
    assert_eq!(
        base.base_file,
        workspace4.path("EditorFiles/_tAll/1001 [alpha].xml")
    );
    assert!(
        report
            .warnings
            .iter()
            .any(|warning| warning.contains("deterministic first match"))
    );
}

#[test]
fn extract_group_writes_modops_wrapper_and_validates_inputs() {
    let (workspace, engine) = assetfix_workspace();
    let assets = r#"<AssetList><Groups><Group GUID="outer"><GUID>100</GUID><Name>Mine</Name><Assets><Asset><Template>Product</Template><Values><Standard><GUID>1001</GUID></Standard></Values></Asset></Assets></Group><Group><GUID>200</GUID><Name>Other</Name></Group></Groups></AssetList>"#;
    workspace.write("source_xml/assets.xml", assets);
    let report = engine.extract_group("100").unwrap();
    assert_eq!(report.group_guid, "100");
    assert_eq!(report.source, workspace.path("source_xml/assets.xml"));
    assert_eq!(report.output, workspace.path("bin/__TEST.xml"));
    assert_eq!(report.attributes_copied, 1);
    let output = workspace.read("bin/__TEST.xml");
    // The original code neither sets ModOp attributes nor XML declarations.
    assert!(
        output.starts_with("<ModOps>\r\n  <ModOp>\r\n    <Group GUID=\"outer\">"),
        "{output}"
    );
    assert!(output.contains("<GUID>100</GUID>"));
    assert!(output.contains("<Name>Mine</Name>"));
    assert!(!output.contains("<Group><GUID>200</GUID>"));
    assert!(!output.contains("Type=\"Replace\""));

    // Missing group: structured error, no output touched.
    let error = engine.extract_group("999").unwrap_err();
    assert!(
        matches!(error, ToolsError::MissingElement { .. }),
        "{error:?}"
    );
    workspace.write("bin/__TEST.xml", "SENTINEL");
    assert!(engine.extract_group("999").is_err());
    assert_eq!(workspace.read("bin/__TEST.xml"), "SENTINEL");

    // Output equal to the assets input is refused.
    let mut layout = engine.layout().clone();
    layout.extract_output_path = layout.extract_assets_path.clone();
    let engine_bad = AssetFix::new(layout);
    let error = engine_bad.extract_group("100").unwrap_err();
    assert!(matches!(error, ToolsError::UnsafePath(_)), "{error:?}");
}

#[test]
fn cli_help_modes_and_world_map_dispatch_use_the_csharp_grammar() {
    let (workspace, engine) = assetfix_workspace();
    let mods = workspace.path("mods");
    let mods_arg = mods.to_string_lossy().into_owned();

    // Help: no args / too few args -> ShortHelp; single -h -> LongHelp.
    assert!(matches!(
        engine.run_cli(&[]).unwrap(),
        AssetFixOutcome::ShortHelp
    ));
    assert!(matches!(
        engine.run_cli(&["only".to_owned()]).unwrap(),
        AssetFixOutcome::ShortHelp
    ));
    assert!(matches!(
        engine.run_cli(&["-h".to_owned()]).unwrap(),
        AssetFixOutcome::LongHelp
    ));
    assert!(ASSETFIX_SHORT_HELP.contains("AssetFix <asset.xml> <result.xml> <lang>"));
    assert!(ASSETFIX_LONG_HELP.contains("<source>"));
    assert!(ASSETFIX_LONG_HELP.contains("-n"));

    // -x <GUID>
    workspace.write(
        "source_xml/assets.xml",
        "<AssetList><Groups><Group><GUID>42</GUID><Name>Extracted</Name></Group></Groups></AssetList>",
    );
    let outcome = engine.run_cli(&["-x".to_owned(), "42".to_owned()]).unwrap();
    match outcome {
        AssetFixOutcome::Extract(report) => assert_eq!(report.group_guid, "42"),
        other => panic!("expected Extract, got {other:?}"),
    }
    assert!(
        workspace
            .read("bin/__TEST.xml")
            .contains("<Name>Extracted</Name>")
    );

    // -w <AnnoMods> <newguid> <x> <y>: path derived from AnnoMods, not layout.
    let outcome = engine
        .run_cli(&[
            mods_arg.clone(),
            "-w".to_owned(),
            "777".to_owned(),
            "12.5".to_owned(),
            "-3.25".to_owned(),
        ])
        .unwrap();
    match outcome {
        AssetFixOutcome::FixWorldMap(report) => {
            assert_eq!(report.new_guid, "777");
            assert!(report.spline_clones_appended >= 1);
        }
        other => panic!("expected FixWorldMap, got {other:?}"),
    }
    let world_map = workspace
        .read("mods/[Sessions] ModTool/data/graphics/ui/3d_objects/world_map/world_map_01.xml");
    assert!(world_map.contains("777_180025"));
    assert!(world_map.contains("<x>12.5</x>"));

    // -l <AnnoMods> <XPath>: readSplines -> splines.txt, NOT splines_count.txt.
    let xpath = "//SplineData/v[Name='110934_103943']/ApproximationPoints/i".to_owned();
    let count_path = engine.layout().splines_count_path.clone();
    let outcome = engine
        .run_cli(&[mods_arg.clone(), "-l".to_owned(), xpath.clone()])
        .unwrap();
    assert!(matches!(outcome, AssetFixOutcome::ReadSplines(_)));
    assert_eq!(workspace.read("bin/splines.txt"), "5.000000|6.000000\r\n");
    assert!(!count_path.exists());

    // Fixed -n <AnnoMods> <XPath>: countSplines -> splines_count.txt.
    let outcome = engine
        .run_cli(&[mods_arg.clone(), "-n".to_owned(), xpath.clone()])
        .unwrap();
    match outcome {
        AssetFixOutcome::CountSplines(report) => {
            assert_eq!(report.count, 1);
            assert_eq!(
                report.points,
                vec![("5.000000".to_owned(), "6.000000".to_owned())]
            );
        }
        other => panic!("expected CountSplines, got {other:?}"),
    }
    assert_eq!(
        workspace.read("bin/splines_count.txt"),
        "15.000000|6.000000\r\n"
    );

    // -s <AnnoMods>: replaceSplines from splines.txt.
    workspace.write("bin/splines.txt", "110934;103943;0\n1.5;0.25;2.5\n");
    let outcome = engine
        .run_cli(&[mods_arg.clone(), "-s".to_owned()])
        .unwrap();
    match outcome {
        AssetFixOutcome::ReplaceSplines(report) => {
            assert!(report.forward_updated);
            assert!(!report.reverse_updated);
        }
        other => panic!("expected ReplaceSplines, got {other:?}"),
    }
    let world_map = workspace
        .read("mods/[Sessions] ModTool/data/graphics/ui/3d_objects/world_map/world_map_01.xml");
    assert!(world_map.contains("<x>1.5</x>"));
    assert!(world_map.contains("<z>2.5</z>"));

    // -d <AnnoMods> <guid>: deleteWorldMap.
    let outcome = engine
        .run_cli(&[mods_arg.clone(), "-d".to_owned(), "180023".to_owned()])
        .unwrap();
    match outcome {
        AssetFixOutcome::DeleteWorldMap(report) => {
            assert!(report.splines_removed >= 1);
            assert!(report.groups_removed >= 1);
        }
        other => panic!("expected DeleteWorldMap, got {other:?}"),
    }
    let world_map = workspace
        .read("mods/[Sessions] ModTool/data/graphics/ui/3d_objects/world_map/world_map_01.xml");
    assert!(!world_map.contains("<Name>180023</Name>"));

    // Main mode from CLI: -y allows overwrite, -c enables comments, unknown
    // flags are ignored (C# args.Contains).
    let partial = workspace.write("work/partial.xml", PARTIAL_GUILDHOUSE);
    let target = workspace.write("work/result.xml", "OLD");
    let args = vec![
        partial.to_string_lossy().into_owned(),
        target.to_string_lossy().into_owned(),
        "english".to_owned(),
        "-y".to_owned(),
        "-c".to_owned(),
        "--unknown".to_owned(),
    ];
    let outcome = engine.run_cli(&args).unwrap();
    match outcome {
        AssetFixOutcome::Main(report) => {
            assert!(report.format.comments_inserted >= 1);
            assert!(report.target_written);
        }
        other => panic!("expected Main, got {other:?}"),
    }
    let output = workspace.read("work/result.xml");
    assert!(output.contains("<!-- Hello - World -->"));
    assert_ne!(output, "OLD");

    // Two arguments fall through to ShortHelp (C# args.Length < 3).
    assert!(matches!(
        engine
            .run_cli(&[partial.to_string_lossy().into_owned(), "x".to_owned()])
            .unwrap(),
        AssetFixOutcome::ShortHelp
    ));
}

#[test]
fn helper_wrappers_and_dead_calc_z_match_the_csharp_functions() {
    // Fixlist helper.
    assert!(is_fixlist_template("Guildhouse"));
    assert!(is_fixlist_template("Product"));
    assert!(!is_fixlist_template("NotInFixlistBase"));
    // CalcZ formula (dead debug helper in AssetFix).
    let value = calc_z(125.0);
    let expected = 250.0 * (153.0 * 125.0 / 125.0 + 25.2169_f64).sqrt() / 153.0 - 27.0;
    assert!((value - expected).abs() < 1e-12);
    assert_eq!(calc_z_string(125.0), value.to_string());
    assert!(value.is_finite());

    // ReadDictionary/translate wrappers.
    let (workspace, engine) = assetfix_workspace();
    let texts = workspace.path("source_xml/texts_english.xml");
    let dictionary = read_dictionary(&texts).unwrap();
    assert_eq!(translate(&dictionary, "900001"), "Hello -- World!");
    assert_eq!(translate(&dictionary, "missing"), "");
    assert_eq!(engine.read_dictionary(&texts).unwrap(), dictionary);
    let (loaded, path) = engine
        .load_translator(&AssetFixLanguage::Named("english".into()))
        .unwrap();
    assert_eq!(loaded, dictionary);
    assert_eq!(path, Some(texts.clone()));
    let (empty, none_path) = engine.load_translator(&AssetFixLanguage::None).unwrap();
    assert!(empty.is_empty());
    assert_eq!(none_path, None);

    // ReadProperties wrapper: only element names whose InnerText is exactly 0.
    let properties = read_properties(&workspace.path("source_xml/properties.xml")).unwrap();
    assert_eq!(properties.len(), 3);
    assert!(properties.contains("InfoDescription") && properties.contains("Text"));
    assert!(properties.contains("TextPool"));
    assert!(!properties.contains("Version"));
    assert!(!properties.contains("NotProperty"));

    // findAllNodes / fix_file / format_xml wrappers.
    let partial = Document::parse(PARTIAL_GUILDHOUSE).unwrap();
    let asset = modtool_tools::common::all_elements(&partial)
        .into_iter()
        .find(|node| partial.name(*node) == Some("Asset"))
        .unwrap();
    let paths = find_all_nodes(&partial, asset);
    assert!(
        paths
            .iter()
            .any(|path| path == "Asset/Values/Standard/GUID")
    );
    assert!(paths.iter().any(|path| path == "Asset/Values/Foo/Bar"));
    assert!(
        paths
            .iter()
            .all(|path| !path.is_empty() && !path.ends_with(' '))
    );

    // format_xml removes vector elements and appends ingredients (non-Africa).
    let mut doc = Document::parse(
        "<ModOps><ModOp GUID=\"1\" Type=\"Replace\" Path=\"/\"><!-- existing --><Asset><Template>Product</Template><Values><Building><Cost><Costs><Item><Amount>1</Amount><VectorElement>v</VectorElement></Item></Costs></Cost></Building></Values></Asset></ModOp></ModOps>",
    )
    .unwrap();
    let property_names = read_properties(&workspace.path("source_xml/properties.xml")).unwrap();
    let translator = read_translator(&Document::parse(support::TEXTS_XML).unwrap())
        .into_iter()
        .collect::<HashMap<_, _>>();
    let report = format_xml(&mut doc, false, &property_names, &translator).unwrap();
    assert_eq!(report.vector_elements_removed, 1);
    assert_eq!(report.ingredients_added, 1);
    let formatted = modtool_tools::pretty::serialize_pretty(&doc);
    assert!(formatted.contains("<Ingredient>1010017</Ingredient>"));
    // formatXML never removes existing comments (only BeautifyXML -c does).
    assert!(formatted.contains("<!-- existing -->"), "{formatted}");

    // fix_file wrapper delegates to the shared AssetSplit implementation.
    let mut base = Document::parse(
        "<ModOps><ModOp GUID=\"1\" Type=\"Replace\" Path=\"/\"><Asset><Template>Product</Template><Values><Standard><GUID>1</GUID></Standard><Foo><Bar>old</Bar></Foo></Values></Asset></ModOp></ModOps>",
    )
    .unwrap();
    let fix = Document::parse(
        "<ModOps><ModOp GUID=\"1\" Type=\"Replace\" Path=\"/\"><Asset><Template>Product</Template><Values><Standard><GUID>22</GUID></Standard><Foo><Bar>new</Bar></Foo></Values></Asset></ModOp></ModOps>",
    )
    .unwrap();
    let report = modtool_tools::assetfix::fix_file(&mut base, &fix).unwrap();
    assert!(report.replacements >= 2);
    let pretty = modtool_tools::pretty::serialize_pretty(&base);
    assert!(pretty.contains("<GUID>22</GUID>"));
    assert!(pretty.contains("<Bar>new</Bar>"));
    assert!(pretty.contains("<ModOp GUID=\"22\""));
}

#[test]
fn real_retail_fixlist_merge_uses_real_templates_properties_and_german_texts() {
    let Some(asset_dir) = retail_asset_dir() else {
        return;
    };
    let Some(texts_german) = retail_texts_path("german") else {
        return;
    };
    let templates_doc =
        Document::parse_bytes(&fs::read(asset_dir.join("templates.xml")).unwrap()).unwrap();
    // Pick a real fixlist template that has Properties (prefer Product).
    let mut template_name: Option<String> = None;
    let mut candidates: Vec<String> = ["Product", "Guildhouse", "FarmBuilding"]
        .into_iter()
        .map(str::to_owned)
        .collect();
    candidates.extend(modtool_anno_fixlist());
    if let Some(root) = templates_doc.root_element() {
        for candidate in &candidates {
            let found = templates_doc
                .descendants_named(root, "Template")
                .any(|template| {
                    templates_doc
                        .child(template, "Name")
                        .map(|name| modtool_tools::common::csharp_inner_text(&templates_doc, name))
                        .as_deref()
                        == Some(candidate.as_str())
                        && templates_doc.child(template, "Properties").is_some()
                });
            if found {
                template_name = Some(candidate.clone());
                break;
            }
        }
    }
    let Some(template_name) = template_name else {
        return;
    };

    let workspace = Workspace::new();
    let partial = workspace.write(
        "partial.xml",
        &format!(
            "<ModOps><ModOp GUID=\"999999999\" Type=\"Replace\" Path=\"/\"><Asset><Template>{template_name}</Template><Values><Standard><GUID>999999999</GUID><Name>rust_real_test</Name><InfoDescription>0</InfoDescription><Version>main</Version></Standard><Foo><Bar>value</Bar><VectorElement>drop</VectorElement></Foo></Values></Asset></ModOp></ModOps>"
        ),
    );
    let target = workspace.path("result.xml");
    let layout = AssetFixLayout {
        source_root: asset_dir.clone(),
        used_templates_path: None,
        editor_files_dir: None,
        world_map_path: workspace.path("worldmap.xml"),
        splines_path: workspace.path("splines.txt"),
        splines_count_path: workspace.path("splines_count.txt"),
        extract_assets_path: workspace.path("assets.xml"),
        extract_output_path: workspace.path("__TEST.xml"),
    };
    let engine = AssetFix::new(layout);
    let mut req = AssetFixRequest::new(&partial, &target, AssetFixLanguage::File(texts_german));
    req.comments = true;
    let report = engine.run_main(&req).unwrap();
    assert_eq!(report.template, template_name);
    assert!(
        report.property_names > 10,
        "property_names={}",
        report.property_names
    );
    assert!(
        report.translator_entries > 1000,
        "translator={}",
        report.translator_entries
    );
    let merge = report.template_merge.expect("real fixlist merge");
    assert!(merge.properties_found);
    let output = fs::read_to_string(&target).unwrap();
    assert!(output.contains(&format!("<Template>{template_name}</Template>")));
    assert!(output.contains("<GUID>999999999</GUID>"));
    assert!(output.contains("<Name>rust_real_test</Name>"));
    assert!(output.contains("<Version>main</Version>"));
    assert!(!output.contains("<VectorElement>"));
    assert!(output.len() > 500, "output too small: {}", output.len());
}

fn modtool_anno_fixlist() -> Vec<String> {
    // Use the public constant from the reused AssetSplit port.
    modtool_anno::legacy_split::FIXLIST
        .iter()
        .map(|name| (*name).to_owned())
        .collect()
}
