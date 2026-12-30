//! Real-data checks against the retail assets sample and the bundled legacy
//! ModTool files. Every test skips (with a message) when its fixture is absent,
//! and never writes outside a temporary directory.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use modtool_anno::splitter::{SplitOptions, split_file};
use modtool_mods::{
    ASSETS_XML_RELATIVE_PATH, CollisionPolicy, CompileOptions, Guid, GuidRegistry, InstallAction,
    InstallRequest, ModMetadata, ModOpsDocument, ModStore, RollbackAction, clone_with_registry,
    compile_to_mod_folder,
};
use tempfile::tempdir;

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .to_path_buf()
}

fn retail_assets() -> PathBuf {
    repo_root().join("target/retail-sample2/data/config/export/main/asset/assets.xml")
}

fn distribution() -> PathBuf {
    repo_root().join("ModTool_5.5/ModTool")
}

fn read_xml_files(dir: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| {
            path.is_file()
                && path
                    .extension()
                    .and_then(|extension| extension.to_str())
                    .is_some_and(|extension| extension.eq_ignore_ascii_case("xml"))
        })
        .collect();
    files.sort();
    files
}

fn copy_tree(source: &Path, destination: &Path) {
    fs::create_dir_all(destination).unwrap();
    for entry in fs::read_dir(source).unwrap() {
        let entry = entry.unwrap();
        let source_path = entry.path();
        let destination_path = destination.join(entry.file_name());
        if source_path.is_dir() {
            copy_tree(&source_path, &destination_path);
        } else {
            fs::copy(&source_path, &destination_path).unwrap();
        }
    }
}

#[test]
fn split_real_achievements_compile_reparse_clone_and_install() {
    let retail = retail_assets();
    if !retail.is_file() {
        eprintln!(
            "skipping retail Achievement round-trip: {} not present",
            retail.display()
        );
        return;
    }
    let temp = tempdir().unwrap();
    let split_dir = temp.path().join("split_achievement");
    let options = SplitOptions {
        templates: BTreeSet::from(["Achievement".to_string()]),
        ..SplitOptions::default()
    };
    let summary = split_file(&retail, &split_dir, &options).unwrap();
    assert_eq!(
        summary.asset_count, 48_866,
        "retail sample asset definition count"
    );
    assert_eq!(
        summary.matched_assets, 2,
        "retail sample has two achievements"
    );
    assert_eq!(summary.written_files, 2);
    assert_eq!(summary.skipped_missing_guid, 0);

    let split_files = read_xml_files(&split_dir);
    assert_eq!(split_files.len(), 2);
    let split_names: Vec<String> = split_files
        .iter()
        .map(|path| path.file_name().unwrap().to_str().unwrap().to_owned())
        .collect();

    let metadata = ModMetadata::new("Achievement").with_description("Split round-trip");
    let compile_options = CompileOptions::default().with_metadata(metadata);
    let out = temp.path().join("new_mods").join("RealAchievements");
    let compiled = compile_to_mod_folder(&split_dir, &out, &compile_options).unwrap();
    assert!(
        compiled.compiled.issues.is_empty(),
        "{:?}",
        compiled.compiled.issues
    );
    assert!(compiled.compiled.skipped.is_empty());
    assert!(compiled.compiled.resources.is_empty());
    assert_eq!(
        compiled.written.files,
        vec![
            "data/config/export/main/asset/assets.xml",
            "modtool.desc",
            "modtool.tag",
        ]
    );

    let compiled_xml = fs::read_to_string(out.join(ASSETS_XML_RELATIVE_PATH)).unwrap();
    assert_eq!(compiled_xml, compiled.compiled.assets_xml);
    assert!(compiled_xml.starts_with("<?xml version=\"1.0\"?>\n<ModOps>\n"));
    assert!(compiled_xml.starts_with(&format!(
        "<?xml version=\"1.0\"?>\n<ModOps>\n<!-- ModTool Achievement -->\n<!-- START {} -->\n",
        split_names[0]
    )));
    assert!(compiled_xml.ends_with("</ModOps>\n"));

    let parsed = ModOpsDocument::parse(&compiled_xml).unwrap();
    assert!(parsed.is_valid(), "{:?}", parsed.issues());
    assert_eq!(parsed.ops().len(), split_files.len());

    // Verify operation order, GUIDs, markers and exact payload preservation
    // against the splitter output (reparsed independently).
    let mut cursor = 0usize;
    let mut split_guids = Vec::new();
    for (index, split_path) in split_files.iter().enumerate() {
        let name = &split_names[index];
        let source_bytes = fs::read(split_path).unwrap();
        let source = ModOpsDocument::parse_bytes(&source_bytes).unwrap();
        assert!(
            source.is_valid(),
            "{:?} issues: {:?}",
            split_path,
            source.issues()
        );
        assert_eq!(source.ops().len(), 1);
        let source_op = &source.ops()[0];
        let compiled_op = &parsed.ops()[index];

        assert_eq!(compiled_op.guid, source_op.guid);
        assert_eq!(compiled_op.op_type, source_op.op_type);
        assert_eq!(compiled_op.path.as_deref(), source_op.path.as_deref());
        assert_eq!(compiled_op.asset_guid(), source_op.asset_guid());
        assert_eq!(
            compiled_op.raw, source_op.raw,
            "payload of {name} must be byte-identical to the splitter output"
        );
        split_guids.extend(source_op.asset_guid());

        let start_marker = format!("<!-- START {name} -->");
        let end_marker = format!("<!-- END {name} -->");
        let start = compiled_xml[cursor..]
            .find(&start_marker)
            .map(|offset| cursor + offset);
        let start = start.unwrap_or_else(|| panic!("missing start marker for {name}"));
        let end = compiled_xml[start..]
            .find(&end_marker)
            .map(|offset| start + offset)
            .unwrap_or_else(|| panic!("missing end marker for {name}"));
        let op_position = compiled_xml[start..]
            .find(&compiled_op.raw)
            .map(|offset| start + offset)
            .unwrap_or_else(|| panic!("payload of {name} missing inside markers"));
        assert!(start < op_position && op_position + compiled_op.raw.len() <= end);
        cursor = end + end_marker.len();
    }
    assert_eq!(parsed.standard_guids(), split_guids.as_slice());
    assert_eq!(compiled.compiled.guids_used, split_guids);

    // Tag/desc metadata written and the comment inserted.
    let tag = fs::read_to_string(out.join("modtool.tag")).unwrap();
    let mut expected_tag = String::from("[ModTool]\r\nAchievement\r\n\r\nGUIDs used:\r\n");
    for guid in &split_guids {
        expected_tag.push_str(&format!("{guid}\n"));
    }
    assert_eq!(tag, expected_tag);
    assert_eq!(
        fs::read_to_string(out.join("modtool.desc")).unwrap(),
        "Split round-trip"
    );

    // Install the compiled folder into a temporary store root.
    let store_root = temp.path().join("game").join("mods");
    let store = ModStore::new(&store_root);
    let install = store.install(&InstallRequest::new(&out)).unwrap();
    assert_eq!(install.action, InstallAction::Install);
    assert_eq!(install.target, store_root.join("RealAchievements"));
    assert!(
        !install.modtool_comment_inserted,
        "already inserted by the compiler"
    );
    assert!(install.xml_warnings.is_empty());
    assert_eq!(
        fs::read(install.target.join(ASSETS_XML_RELATIVE_PATH)).unwrap(),
        compiled_xml.as_bytes()
    );
    assert_eq!(
        fs::read_to_string(install.target.join("modtool.tag")).unwrap(),
        tag
    );
    let installed =
        ModOpsDocument::parse_file(&install.target.join(ASSETS_XML_RELATIVE_PATH)).unwrap();
    assert!(installed.is_valid());
    assert_eq!(installed.ops().len(), 2);

    // Clone the first real Achievement wrapper with a registry allocated GUID.
    let mut registry = GuidRegistry::new();
    let registered = registry.collect_mod_folder(&out).unwrap();
    assert!(
        registered >= 2,
        "expected at least both asset GUIDs registered"
    );
    assert!(registry.contains(split_guids[0]));
    let clone_source = fs::read(&split_files[0]).unwrap();
    let clone = clone_with_registry(&clone_source, &mut registry, &Default::default()).unwrap();
    assert_eq!(clone.old_guid, split_guids[0]);
    assert_eq!(clone.new_guid, Guid::new(1_400_000_000));
    assert_eq!(clone.anchor_guid, Guid::new(130_248));
    assert!(registry.contains(clone.new_guid));
    let cloned_doc = ModOpsDocument::parse_bytes(&clone.xml).unwrap();
    assert!(cloned_doc.is_valid(), "{:?}", cloned_doc.issues());
    let cloned_op = &cloned_doc.ops()[0];
    assert_eq!(cloned_op.guid, Some(Guid::new(130_248)));
    assert!(cloned_op.is_type("addnextsibling"));
    assert_eq!(cloned_op.path, None);
    assert_eq!(cloned_op.asset_guid(), Some(clone.new_guid));
    let original_doc = ModOpsDocument::parse_bytes(&clone_source).unwrap();
    let original_op = &original_doc.ops()[0];
    assert_eq!(
        cloned_op.asset().unwrap().template,
        original_op.asset().unwrap().template
    );
    assert_eq!(
        cloned_op.asset().unwrap().name,
        original_op.asset().unwrap().name
    );
    let cloned_text = clone.xml_text().unwrap();
    assert!(!cloned_text.contains(&clone.old_guid.to_string()));
    assert!(!cloned_text.contains("<ID>"));
    let cloned_dom = cloned_doc.document();
    let root = cloned_dom.root_element().unwrap();
    let cloned_asset = cloned_dom.descendants_named(root, "Asset").next().unwrap();
    assert_eq!(
        cloned_dom
            .path_text(cloned_asset, &["Values", "Locked", "DefaultLockedState"])
            .as_deref(),
        Some("0")
    );

    // A cloned wrapper can be compiled as a project fragment.
    let clone_project = temp.path().join("clone_project");
    fs::create_dir_all(&clone_project).unwrap();
    let clone_name = format!("{} [{} CLONE].xml", clone.new_guid, "Achievement");
    fs::write(clone_project.join(&clone_name), &clone.xml).unwrap();
    let clone_compiled = compile_to_mod_folder(
        &clone_project,
        &temp.path().join("new_mods").join("CloneMod"),
        &CompileOptions::default(),
    )
    .unwrap();
    let clone_assets = ModOpsDocument::parse(&clone_compiled.compiled.assets_xml).unwrap();
    assert!(clone_assets.is_valid(), "{:?}", clone_assets.issues());
    assert_eq!(clone_assets.ops().len(), 1);
    assert_eq!(clone_assets.ops()[0].raw, cloned_op.raw);
}

#[test]
fn retail_catalog_guid_collection_matches_catalog_and_allocates_free_base() {
    let retail = retail_assets();
    if !retail.is_file() {
        eprintln!(
            "skipping retail catalog GUID test: {} not present",
            retail.display()
        );
        return;
    }
    let mut registry = GuidRegistry::new();
    let inserted = registry.collect_catalog_file(&retail).unwrap();
    assert_eq!(inserted, 48_866, "real retail asset definition count");
    assert_eq!(registry.len(), 48_866);
    // The real sample has no duplicate GUIDs.
    assert!(
        registry.collisions().is_empty(),
        "{:?}",
        registry.collisions()
    );
    assert!(registry.contains(Guid::new(999_272)));
    assert!(registry.contains(Guid::new(1_010_343)));
    assert!(!registry.contains(Guid::new(1_400_000_000)));
    // Base GUID 1,400,000,000 is free in the retail catalogue.
    assert_eq!(registry.allocate().unwrap(), Guid::new(1_400_000_000));
    assert_eq!(registry.allocate().unwrap(), Guid::new(1_400_000_001));
    assert_eq!(registry.len(), 48_868);

    // Legacy hard-coded reservations do not collide with retail data and are
    // skipped when allocating in their range.
    let mut legacy = GuidRegistry::with_base(1_700_009_001);
    assert_eq!(legacy.collect_catalog_file(&retail).unwrap(), 48_866);
    assert_eq!(legacy.reserve_legacy_builtin_guids(), 19);
    assert_eq!(legacy.allocate().unwrap(), Guid::new(1_700_009_013));
}

#[test]
fn bundled_legacy_editorfiles_and_example_mods_are_packed_and_installed() {
    let dist = distribution();
    let fertility_dir = dist.join("EditorFiles/Fertility");
    if !fertility_dir.is_dir() {
        eprintln!(
            "skipping bundled legacy EditorFiles test: {} not present",
            fertility_dir.display()
        );
        return;
    }
    let temp = tempdir().unwrap();

    // The known real wrapper: lowercase `replace`, comments and non-ASCII text.
    let known = fertility_dir.join("114327 [Enbesa].xml");
    if known.is_file() {
        let bytes = fs::read(&known).unwrap();
        let doc = ModOpsDocument::parse_bytes(&bytes).unwrap();
        assert!(doc.is_valid(), "{:?}", doc.issues());
        assert_eq!(doc.ops().len(), 1);
        let op = &doc.ops()[0];
        assert_eq!(op.guid, Some(Guid::new(114_327)));
        assert_eq!(op.op_type, "replace");
        assert_eq!(op.path.as_deref(), Some("//AllowedFertilities"));
        assert!(op.raw.contains("<!-- Flachs-Fruchtbarkeit -->"));
        assert!(doc.source().contains("Gew\u{00fc}rz"));
        assert_eq!(
            op.raw,
            doc.inner().trim(),
            "trimmed wrapper body equals the op"
        );
    }

    // Copy up to three real per-asset wrappers into a project and compile.
    let mut project_names: Vec<String> = Vec::new();
    let project = temp.path().join("fertility_project");
    fs::create_dir_all(&project).unwrap();
    for path in read_xml_files(&fertility_dir) {
        if project_names.len() == 3 {
            break;
        }
        let Ok(bytes) = fs::read(&path) else { continue };
        let Ok(doc) = ModOpsDocument::parse_bytes(&bytes) else {
            continue;
        };
        if !doc.is_valid() || doc.ops().is_empty() {
            continue;
        }
        let name = path.file_name().unwrap().to_str().unwrap().to_owned();
        fs::write(project.join(&name), &bytes).unwrap();
        project_names.push(name);
    }
    assert!(
        !project_names.is_empty(),
        "no valid fertility wrappers found"
    );
    // The compiler orders fragments by project-relative name string; mirror
    // that ordering for the index-based comparison below.
    project_names.sort();
    let compiled = compile_to_mod_folder(
        &project,
        &temp.path().join("new_mods").join("FertilityMod"),
        &CompileOptions::default(),
    )
    .unwrap();
    let compiled_doc = ModOpsDocument::parse(&compiled.compiled.assets_xml).unwrap();
    assert!(compiled_doc.is_valid(), "{:?}", compiled_doc.issues());
    let total_ops: usize = project_names
        .iter()
        .map(|name| {
            ModOpsDocument::parse_file(&project.join(name))
                .unwrap()
                .ops()
                .len()
        })
        .sum();
    assert_eq!(compiled_doc.ops().len(), total_ops);
    // Some real wrappers bundle many operations (e.g. 000000 [FarmFix].xml has
    // 84 replacements in one file), so walk the compiled operation list with a
    // running offset rather than assuming one op per fragment.
    let mut offset = 0usize;
    for name in &project_names {
        let source = ModOpsDocument::parse_file(&project.join(name)).unwrap();
        for (local, source_op) in source.ops().iter().enumerate() {
            let compiled_op = &compiled_doc.ops()[offset + local];
            assert_eq!(compiled_op.guid, source_op.guid, "GUID mismatch in {name}");
            assert_eq!(
                compiled_op.raw,
                source_op.raw,
                "payload mismatch in {name} (ModOp {})",
                local + 1
            );
        }
        offset += source.ops().len();
    }
    assert_eq!(offset, total_ops);
    assert_eq!(
        compiled
            .compiled
            .fragments
            .iter()
            .map(|fragment| (fragment.name.as_str(), fragment.op_count))
            .collect::<Vec<_>>(),
        vec![
            ("000000 [FarmFix].xml", 84),
            ("114327 [Enbesa].xml", 1),
            ("160001 [Die Arktis].xml", 1),
        ]
    );
    assert!(
        compiled
            .compiled
            .assets_xml
            .contains("<!-- Flachs-Fruchtbarkeit -->")
    );

    // Real CRLF + ISO-8859-1 mod (zzzTrigger) compiles and installs.
    let trigger_assets = dist.join("res/zzzTrigger/data/config/export/main/asset/assets.xml");
    if trigger_assets.is_file() {
        let trigger_doc = ModOpsDocument::parse_file(&trigger_assets).unwrap();
        assert!(trigger_doc.is_valid(), "{:?}", trigger_doc.issues());
        // The shipped trigger mod bundles two addNextSibling operations.
        assert_eq!(trigger_doc.ops().len(), 2);
        for (op, expected_guid) in trigger_doc
            .ops()
            .iter()
            .zip([2_100_000_001u32, 2_100_000_002])
        {
            assert_eq!(op.guid, Some(Guid::new(130_248)));
            assert!(op.is_type("addnextsibling"));
            assert_eq!(op.path, None);
            assert_eq!(op.asset_guid(), Some(Guid::new(expected_guid)));
        }
        assert!(trigger_doc.source().contains("\r\n"));

        let project = temp.path().join("trigger_project");
        fs::create_dir_all(&project).unwrap();
        fs::write(
            project.join("zzzTrigger.xml"),
            fs::read(&trigger_assets).unwrap(),
        )
        .unwrap();
        let trigger_out = temp.path().join("new_mods").join("TriggerMod");
        let _compiled =
            compile_to_mod_folder(&project, &trigger_out, &CompileOptions::default()).unwrap();
        let compiled_doc =
            ModOpsDocument::parse_file(&trigger_out.join(ASSETS_XML_RELATIVE_PATH)).unwrap();
        assert!(compiled_doc.is_valid(), "{:?}", compiled_doc.issues());
        assert_eq!(compiled_doc.ops().len(), trigger_doc.ops().len());
        // The CRLF line endings inside the payload are preserved verbatim.
        for (compiled_op, source_op) in compiled_doc.ops().iter().zip(trigger_doc.ops()) {
            assert_eq!(
                compiled_op.raw, source_op.raw,
                "CRLF payload must be preserved byte-for-byte"
            );
        }
        let store = ModStore::new(temp.path().join("game/mods"));
        let installed = store
            .install(
                &InstallRequest::new(&trigger_out)
                    .with_name("zzzTrigger")
                    .with_metadata(
                        ModMetadata::new("Trigger").with_description("Register Trigger"),
                    ),
            )
            .unwrap();
        assert!(installed.modtool_comment_inserted);
        let installed_xml =
            fs::read_to_string(installed.target.join(ASSETS_XML_RELATIVE_PATH)).unwrap();
        assert!(installed_xml.contains("<!-- ModTool Trigger -->"));
        assert!(ModOpsDocument::parse(&installed_xml).unwrap().is_valid());
        assert_eq!(
            fs::read_to_string(installed.target.join("modtool.tag")).unwrap(),
            "[ModTool]\r\nTrigger\r\n\r\nGUIDs used:\r\n2100000001\r\n2100000002\r\n"
        );
    }

    // Real ModToolLogo mod: 2-line tag/desc preserved without metadata, and
    // regenerated with the full CREATEMODTAG format when metadata is supplied.
    let logo = dist.join("res/ModToolLogo");
    if logo.is_dir() {
        let copied = temp.path().join("legacy_copy").join("ModToolLogo");
        copy_tree(&logo, &copied);
        let store = ModStore::new(temp.path().join("game/mods"));

        let preserved = store.install(&InstallRequest::new(&copied)).unwrap();
        assert_eq!(preserved.action, InstallAction::Install);
        assert!(!preserved.modtool_comment_inserted);
        assert_eq!(
            fs::read(preserved.target.join("modtool.tag")).unwrap(),
            fs::read(logo.join("modtool.tag")).unwrap()
        );
        assert_eq!(
            fs::read(preserved.target.join("modtool.desc")).unwrap(),
            fs::read(logo.join("modtool.desc")).unwrap()
        );
        assert_eq!(
            fs::read(preserved.target.join(ASSETS_XML_RELATIVE_PATH)).unwrap(),
            fs::read(logo.join(ASSETS_XML_RELATIVE_PATH)).unwrap()
        );
        let logo_doc =
            ModOpsDocument::parse_file(&preserved.target.join(ASSETS_XML_RELATIVE_PATH)).unwrap();
        assert!(logo_doc.is_valid(), "{:?}", logo_doc.issues());
        assert_eq!(logo_doc.ops().len(), 2);
        assert!(logo_doc.ops()[0].is_type("addnextsibling"));
        assert_eq!(
            logo_doc.ops()[0].asset_guid(),
            Some(Guid::new(1_399_999_991))
        );
        assert!(logo_doc.ops()[1].is_type("add"));

        let regenerated = store
            .install(
                &InstallRequest::new(&copied)
                    .with_name("ModToolLogoRegenerated")
                    .with_metadata(
                        ModMetadata::new("ModTool Logo").with_description("ModTool Logo"),
                    ),
            )
            .unwrap();
        assert_eq!(regenerated.action, InstallAction::Install);
        assert!(regenerated.modtool_comment_inserted);
        assert_eq!(
            fs::read_to_string(regenerated.target.join("modtool.tag")).unwrap(),
            "[ModTool]\r\nModTool Logo\r\n\r\nGUIDs used:\r\n1399999991\r\n"
        );
        assert_eq!(
            fs::read_to_string(regenerated.target.join("modtool.desc")).unwrap(),
            "ModTool Logo"
        );
        let assets = fs::read_to_string(regenerated.target.join(ASSETS_XML_RELATIVE_PATH)).unwrap();
        assert!(assets.contains("<!-- ModTool ModTool Logo -->"));
        assert!(ModOpsDocument::parse(&assets).unwrap().is_valid());

        // Installing a second time with Backup moves the previous folder aside.
        let backup = store
            .install(&InstallRequest::new(&copied).with_collision(CollisionPolicy::Backup))
            .unwrap();
        assert_eq!(backup.action, InstallAction::Backup);
        assert_eq!(
            backup.backup_path,
            Some(store.root().join("-ModToolLogo.0001"))
        );
        let rollback = store.rollback(&backup).unwrap();
        assert_eq!(rollback.action, RollbackAction::RestoredBackup);
        assert!(store.root().join("ModToolLogo").is_dir());
    }

    // Real package-style mod with a legacy 2-line tag.
    let pendler = dist.join("res/pendler_workforce");
    if pendler.is_dir() {
        let copied = temp.path().join("legacy_copy2").join("pendler_workforce");
        copy_tree(&pendler, &copied);
        let store = ModStore::new(temp.path().join("game/mods2"));
        let installed = store.install(&InstallRequest::new(&copied)).unwrap();
        assert_eq!(installed.action, InstallAction::Install);
        assert_eq!(
            fs::read(installed.target.join("modtool.tag")).unwrap(),
            fs::read(pendler.join("modtool.tag")).unwrap()
        );
        assert_eq!(
            fs::read(installed.target.join("modtool.tag")).unwrap(),
            b"Created with ModTool\r\nPublic\r\n"
        );
        let pendler_doc =
            ModOpsDocument::parse_file(&installed.target.join(ASSETS_XML_RELATIVE_PATH)).unwrap();
        assert!(pendler_doc.is_valid(), "{:?}", pendler_doc.issues());
        assert!(pendler_doc.ops().len() >= 2);
        assert!(
            pendler_doc
                .source()
                .contains("<!-- ModTool MOD package -->")
        );
    }
}
