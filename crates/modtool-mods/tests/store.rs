use std::fs;
use std::path::{Path, PathBuf};

use modtool_mods::{
    ASSETS_XML_RELATIVE_PATH, CollisionPolicy, CompileOptions, Guid, InstallAction, InstallOutcome,
    InstallRequest, ModFileKind, ModMetadata, ModOpsDocument, ModStore, RollbackAction, StoreError,
    WriteOptions, compile_to_mod_folder_with, next_backup_path, validate_mod_name,
    validate_mod_relative_path,
};
use tempfile::tempdir;

const ASSETS_REL: &str = ASSETS_XML_RELATIVE_PATH;

fn write_file(path: &Path, content: impl AsRef<[u8]>) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, content).unwrap();
}

fn mod_assets(guid: &str, name: &str) -> String {
    format!(
        "<?xml version=\"1.0\"?>\n<ModOps>\n  <ModOp GUID=\"{guid}\" Type=\"Replace\" Path=\"/\">\n    <Asset>\n      <Template>Product</Template>\n      <Values>\n        <Standard>\n          <GUID>{guid}</GUID>\n          <Name>{name}</Name>\n        </Standard>\n      </Values>\n    </Asset>\n  </ModOp>\n</ModOps>\n"
    )
}

fn make_mod(dir: &Path, guid: &str, name: &str) -> PathBuf {
    write_file(&dir.join(ASSETS_REL), mod_assets(guid, name));
    dir.to_path_buf()
}

fn names_in(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

fn snapshot_tree(root: &Path) -> Vec<(String, Vec<u8>)> {
    fn walk(dir: &Path, prefix: &str, out: &mut Vec<(String, Vec<u8>)>) {
        let mut entries: Vec<_> = fs::read_dir(dir)
            .unwrap()
            .map(|entry| entry.unwrap())
            .collect();
        entries.sort_by_key(|entry| entry.file_name());
        for entry in entries {
            let name = entry.file_name().to_string_lossy().into_owned();
            let rel = if prefix.is_empty() {
                name
            } else {
                format!("{prefix}/{name}")
            };
            let path = entry.path();
            if path.is_dir() {
                walk(&path, &rel, out);
            } else {
                out.push((rel, fs::read(&path).unwrap()));
            }
        }
    }
    let mut out = Vec::new();
    if root.exists() {
        walk(root, "", &mut out);
    }
    out
}

fn hidden_entries(dir: &Path) -> Vec<String> {
    let mut hidden: Vec<String> = names_in(dir)
        .into_iter()
        .filter(|name| name.starts_with('.'))
        .collect();
    hidden.sort();
    hidden
}

#[test]
fn plan_and_dry_run_are_read_only_and_match_the_real_install() {
    let temp = tempdir().unwrap();
    let source = temp.path().join("new_mods/MyMod");
    make_mod(&source, "1400000001", "My Widget");
    write_file(&source.join("data/config/gui/texts_en.xml"), "<Texts/>");
    write_file(
        &source.join("data/modgraphics/icons/icon_widget.png"),
        [1u8, 2, 3],
    );
    fs::create_dir_all(source.join("data/empty_dir")).unwrap();
    write_file(&source.join("modinfo.json"), "{}");

    let root = temp.path().join("game/mods");
    let store = ModStore::new(&root);
    let metadata = ModMetadata::new("Product").with_description("My description");
    let request = InstallRequest::new(&source).with_metadata(metadata.clone());

    let plan = store.plan(&request).unwrap();
    assert_eq!(plan.root, root);
    assert_eq!(plan.source, source);
    assert_eq!(plan.name, "MyMod");
    assert_eq!(plan.target, root.join("MyMod"));
    assert_eq!(plan.action, InstallAction::Install);
    assert!(plan.backup_path.is_none());
    assert_eq!(plan.metadata, Some(metadata.clone()));
    assert_eq!(plan.guids_used, vec![Guid::new(1_400_000_001)]);
    assert!(plan.xml_warnings.is_empty());
    assert!(plan.modtool_comment_inserted);
    assert_eq!(
        plan.tag_contents.as_deref(),
        Some("[ModTool]\r\nProduct\r\n\r\nGUIDs used:\r\n1400000001\r\n")
    );
    assert_eq!(plan.desc_contents.as_deref(), Some("My description"));
    let rel_paths: Vec<&str> = plan
        .files
        .iter()
        .map(|file| file.relative_path.as_str())
        .collect();
    assert_eq!(
        rel_paths,
        vec![
            "data/config/export/main/asset/assets.xml",
            "data/config/gui/texts_en.xml",
            "data/modgraphics/icons/icon_widget.png",
            "modinfo.json",
            "modtool.desc",
            "modtool.tag",
        ]
    );
    assert_eq!(
        plan.files
            .iter()
            .find(|file| file.relative_path == ASSETS_REL)
            .unwrap()
            .kind,
        ModFileKind::AssetsXml
    );
    assert_eq!(
        plan.files
            .iter()
            .find(|file| file.relative_path == "modtool.tag")
            .unwrap()
            .kind,
        ModFileKind::ModToolTag
    );
    assert_eq!(
        plan.files
            .iter()
            .find(|file| file.relative_path == "modtool.desc")
            .unwrap()
            .kind,
        ModFileKind::ModToolDesc
    );
    assert_eq!(
        plan.files
            .iter()
            .find(|file| file.relative_path == "modinfo.json")
            .unwrap()
            .kind,
        ModFileKind::ModInfo
    );
    assert!(plan.directories.contains(&"data/empty_dir".to_owned()));
    let assets_plan = plan
        .files
        .iter()
        .find(|file| file.relative_path == ASSETS_REL)
        .unwrap();
    assert_eq!(assets_plan.sha256.len(), 64);
    assert!(assets_plan.size > 0);
    // The source assets.xml is rewritten with the FIXMODTAGS comment, so the
    // planned hash differs from the raw source file hash.
    assert_eq!(
        plan.files
            .iter()
            .filter(|file| file.kind == ModFileKind::AssetsXml)
            .count(),
        1
    );

    // Planning must not create the destination root or write anything.
    assert!(!root.exists());
    assert_eq!(snapshot_tree(&source).len(), 4);
    assert!(!source.join("modtool.tag").exists());

    // Dry run mirrors the plan and writes nothing.
    let dry = store.install(&request.clone().dry_run()).unwrap();
    assert!(dry.dry_run);
    assert_eq!(dry.action, InstallAction::Install);
    assert_eq!(dry.files, plan.files);
    assert_eq!(dry.target, plan.target);
    assert!(dry.backup_path.is_none());
    assert!(dry.leftover_paths.is_empty());
    assert!(!root.exists());
    assert!(!source.join("modtool.tag").exists());

    // Real install.
    let outcome = store.install(&request).unwrap();
    assert!(!outcome.dry_run);
    assert_eq!(outcome.action, InstallAction::Install);
    assert_eq!(outcome.files, plan.files);
    assert_eq!(outcome.backup_path, None);
    assert!(outcome.leftover_paths.is_empty());
    assert!(outcome.modtool_comment_inserted);
    assert_eq!(outcome.target, root.join("MyMod"));

    let target = root.join("MyMod");
    let installed_xml = fs::read_to_string(target.join(ASSETS_REL)).unwrap();
    assert!(installed_xml.contains("<!-- ModTool Product -->"));
    let parsed = ModOpsDocument::parse(&installed_xml).unwrap();
    assert!(parsed.is_valid(), "{:?}", parsed.issues());
    assert_eq!(
        fs::read_to_string(target.join("modtool.tag")).unwrap(),
        plan.tag_contents.clone().unwrap()
    );
    assert_eq!(
        fs::read_to_string(target.join("modtool.desc")).unwrap(),
        "My description"
    );
    assert_eq!(
        fs::read(target.join("data/modgraphics/icons/icon_widget.png")).unwrap(),
        vec![1u8, 2, 3]
    );
    assert_eq!(
        fs::read_to_string(target.join("modinfo.json")).unwrap(),
        "{}"
    );
    assert_eq!(
        fs::read_to_string(target.join("data/config/gui/texts_en.xml")).unwrap(),
        "<Texts/>"
    );
    assert!(target.join("data/empty_dir").is_dir());
    assert_eq!(
        fs::read_dir(target.join("data/empty_dir")).unwrap().count(),
        0
    );

    // Source folder was not modified.
    assert!(!source.join("modtool.tag").exists());
    assert!(!source.join("modtool.desc").exists());
    assert!(
        !fs::read_to_string(source.join(ASSETS_REL))
            .unwrap()
            .contains("<!-- ModTool")
    );

    // No staging directories or other artifacts leaked into the root.
    assert_eq!(names_in(&root), vec!["MyMod".to_owned()]);
    assert!(hidden_entries(&root).is_empty());

    // Plan after install: Error policy reports the collision.
    let error = store.plan(&request).unwrap_err();
    assert!(
        matches!(error, StoreError::TargetExists(ref path) if path == &target),
        "{error:?}"
    );
    let error = store.install(&request).unwrap_err();
    assert!(matches!(error, StoreError::TargetExists(_)), "{error:?}");

    // Backup plan prediction matches the real backup slot without writing.
    let backup_request = InstallRequest::new(&source).with_collision(CollisionPolicy::Backup);
    let backup_plan = store.plan(&backup_request).unwrap();
    assert_eq!(backup_plan.action, InstallAction::Backup);
    assert_eq!(backup_plan.backup_path, Some(root.join("-MyMod.0001")));
    assert!(!root.join("-MyMod.0001").exists());
    let backup_dry = store.install(&backup_request.clone().dry_run()).unwrap();
    assert_eq!(backup_dry.action, InstallAction::Backup);
    assert_eq!(backup_dry.backup_path, Some(root.join("-MyMod.0001")));
    assert!(!root.join("-MyMod.0001").exists());
    assert_eq!(
        fs::read_to_string(target.join("data/config/gui/texts_en.xml")).unwrap(),
        "<Texts/>"
    );
}

#[test]
fn collision_policies_and_first_free_backup_slot() {
    let temp = tempdir().unwrap();
    let root = temp.path().join("mods");
    let store = ModStore::new(&root);
    let source_v1 = temp.path().join("build/MyMod");
    make_mod(&source_v1, "1400000001", "V1");
    write_file(&source_v1.join("data/only_v1.txt"), "v1");
    let source_v2 = temp.path().join("build2/MyMod");
    make_mod(&source_v2, "1400000002", "V2");
    write_file(&source_v2.join("data/only_v2.txt"), "v2");
    let target = root.join("MyMod");

    // Fresh v1 install.
    let first = store.install(&InstallRequest::new(&source_v1)).unwrap();
    assert_eq!(first.action, InstallAction::Install);
    assert_eq!(
        fs::read_to_string(target.join("data/only_v1.txt")).unwrap(),
        "v1"
    );

    // Occupy backup slots 0001 (directory) and 0003 (file).
    write_file(&root.join("-MyMod.0001/marker.txt"), "occupied-dir");
    fs::write(root.join("-MyMod.0003"), "occupied-file").unwrap();

    // Error (default): fails and leaves v1 untouched.
    let error = store.install(&InstallRequest::new(&source_v2)).unwrap_err();
    assert!(
        matches!(error, StoreError::TargetExists(ref path) if path == &target),
        "{error:?}"
    );
    assert_eq!(
        fs::read_to_string(target.join("data/only_v1.txt")).unwrap(),
        "v1"
    );
    assert!(!target.join("data/only_v2.txt").exists());
    assert!(!root.join("-MyMod.0002").exists());

    // Skip: preview and real result.
    let skip_request = InstallRequest::new(&source_v2).with_collision(CollisionPolicy::Skip);
    let plan = store.plan(&skip_request).unwrap();
    assert_eq!(plan.action, InstallAction::Skip);
    assert!(plan.backup_path.is_none());
    assert!(!plan.files.is_empty());
    let skip_dry = store.install(&skip_request.clone().dry_run()).unwrap();
    assert!(skip_dry.dry_run);
    assert_eq!(skip_dry.action, InstallAction::Skip);
    assert_eq!(skip_dry.files, plan.files);
    let skipped = store.install(&skip_request).unwrap();
    assert!(!skipped.dry_run);
    assert_eq!(skipped.action, InstallAction::Skip);
    assert!(
        skipped.files.is_empty(),
        "a skipped install writes no files"
    );
    assert!(skipped.backup_path.is_none());
    assert_eq!(
        fs::read_to_string(target.join("data/only_v1.txt")).unwrap(),
        "v1"
    );
    assert!(!target.join("data/only_v2.txt").exists());

    // Backup: first free slot is 0002 because 0001 and 0003 are occupied.
    let backup_request = InstallRequest::new(&source_v2).with_collision(CollisionPolicy::Backup);
    let backup_plan = store.plan(&backup_request).unwrap();
    assert_eq!(backup_plan.action, InstallAction::Backup);
    assert_eq!(backup_plan.backup_path, Some(root.join("-MyMod.0002")));
    let backed_up = store.install(&backup_request).unwrap();
    assert_eq!(backed_up.action, InstallAction::Backup);
    assert_eq!(backed_up.backup_path, Some(root.join("-MyMod.0002")));
    assert!(backed_up.leftover_paths.is_empty());
    assert_eq!(
        fs::read_to_string(root.join("-MyMod.0002/data/only_v1.txt")).unwrap(),
        "v1"
    );
    assert_eq!(
        fs::read_to_string(root.join("-MyMod.0002/data/config/export/main/asset/assets.xml"))
            .unwrap(),
        mod_assets("1400000001", "V1")
    );
    assert_eq!(
        fs::read_to_string(target.join("data/only_v2.txt")).unwrap(),
        "v2"
    );
    assert!(!target.join("data/only_v1.txt").exists());
    // Pre-existing backups were not touched.
    assert_eq!(
        fs::read_to_string(root.join("-MyMod.0001/marker.txt")).unwrap(),
        "occupied-dir"
    );
    assert_eq!(
        fs::read_to_string(root.join("-MyMod.0003")).unwrap(),
        "occupied-file"
    );
    // The source assets.xml is preserved because no metadata was supplied
    // (the target already has metadata from the source folder's own copy? No:
    // source v1/v2 have no tag; install without metadata copies no tag).
    assert_eq!(
        fs::read_to_string(target.join(ASSETS_REL)).unwrap(),
        mod_assets("1400000002", "V2")
    );

    // A second backup takes the next free four-digit slot (0004).
    let second = store
        .install(&InstallRequest::new(&source_v1).with_collision(CollisionPolicy::Backup))
        .unwrap();
    assert_eq!(second.action, InstallAction::Backup);
    assert_eq!(second.backup_path, Some(root.join("-MyMod.0004")));
    assert_eq!(
        fs::read_to_string(root.join("-MyMod.0004/data/only_v2.txt")).unwrap(),
        "v2"
    );
    assert_eq!(
        fs::read_to_string(target.join("data/only_v1.txt")).unwrap(),
        "v1"
    );

    // No hidden staging artifacts remain.
    let hidden: Vec<String> = names_in(&root)
        .into_iter()
        .filter(|name| name.starts_with('.'))
        .collect();
    assert!(hidden.is_empty(), "hidden leftovers: {hidden:?}");
}

#[test]
fn replace_policy_swaps_without_a_retained_backup_and_rollback_removes_it() {
    let temp = tempdir().unwrap();
    let root = temp.path().join("mods");
    let store = ModStore::new(&root);
    let source_v1 = temp.path().join("build/MyMod");
    make_mod(&source_v1, "1400000001", "V1");
    write_file(&source_v1.join("data/only_v1.txt"), "v1");
    let source_v2 = temp.path().join("build2/MyMod");
    make_mod(&source_v2, "1400000002", "V2");
    write_file(&source_v2.join("data/only_v2.txt"), "v2");
    let target = root.join("MyMod");

    store.install(&InstallRequest::new(&source_v1)).unwrap();
    let request = InstallRequest::new(&source_v2).with_collision(CollisionPolicy::Replace);
    let plan = store.plan(&request).unwrap();
    assert_eq!(plan.action, InstallAction::Replace);
    assert!(plan.backup_path.is_none());
    let outcome = store.install(&request).unwrap();
    assert_eq!(outcome.action, InstallAction::Replace);
    assert!(outcome.backup_path.is_none());
    assert!(outcome.leftover_paths.is_empty());
    assert_eq!(outcome.files, plan.files);
    assert_eq!(
        fs::read_to_string(target.join("data/only_v2.txt")).unwrap(),
        "v2"
    );
    assert!(
        !target.join("data/only_v1.txt").exists(),
        "old files must not linger"
    );
    assert_eq!(names_in(&root), vec!["MyMod".to_owned()]);
    assert!(hidden_entries(&root).is_empty());

    // Replace retains no previous copy: rollback removes the new install.
    let rollback = store.rollback(&outcome).unwrap();
    assert_eq!(rollback.action, RollbackAction::RemovedInstalled);
    assert_eq!(rollback.target, target);
    assert!(rollback.backup_path.is_none());
    assert!(!target.exists());
    assert!(hidden_entries(&root).is_empty());
    let error = store.rollback(&outcome).unwrap_err();
    assert!(
        matches!(error, StoreError::NothingToRollback(_)),
        "{error:?}"
    );
}

#[test]
fn rollback_restores_backups_and_removes_fresh_installs() {
    let temp = tempdir().unwrap();
    let root = temp.path().join("mods");
    let store = ModStore::new(&root);
    let source_v1 = temp.path().join("build/MyMod");
    make_mod(&source_v1, "1400000001", "V1");
    write_file(&source_v1.join("data/only_v1.txt"), "v1");
    let source_v2 = temp.path().join("build2/MyMod");
    make_mod(&source_v2, "1400000002", "V2");
    write_file(&source_v2.join("data/only_v2.txt"), "v2");
    let target = root.join("MyMod");

    // Fresh install → rollback removes the target.
    let fresh = store.install(&InstallRequest::new(&source_v1)).unwrap();
    assert_eq!(fresh.action, InstallAction::Install);
    let rollback = store.rollback(&fresh).unwrap();
    assert_eq!(rollback.action, RollbackAction::RemovedInstalled);
    assert!(!target.exists());
    assert!(root.is_dir());

    // Install v1 again, then v2 with backup.
    store.install(&InstallRequest::new(&source_v1)).unwrap();
    let old_snapshot = snapshot_tree(&source_v1);
    let backup_outcome = store
        .install(&InstallRequest::new(&source_v2).with_collision(CollisionPolicy::Backup))
        .unwrap();
    let backup_path = backup_outcome.backup_path.clone().unwrap();
    assert_eq!(backup_path, root.join("-MyMod.0001"));
    assert_eq!(snapshot_tree(&target), snapshot_tree(&source_v2));
    assert_eq!(snapshot_tree(&backup_path), old_snapshot);

    let restored = store.rollback(&backup_outcome).unwrap();
    assert_eq!(restored.action, RollbackAction::RestoredBackup);
    assert_eq!(restored.target, target);
    assert_eq!(restored.backup_path, Some(backup_path.clone()));
    assert!(!backup_path.exists(), "backup is consumed by restore");
    assert_eq!(snapshot_tree(&target), old_snapshot);
    assert_eq!(
        fs::read_to_string(target.join("data/only_v1.txt")).unwrap(),
        "v1"
    );
    assert!(!target.join("data/only_v2.txt").exists());
    assert_eq!(names_in(&root), vec!["MyMod".to_owned()]);
    assert!(hidden_entries(&root).is_empty());
    // Rolling back twice is refused.
    let error = store.rollback(&backup_outcome).unwrap_err();
    assert!(
        matches!(error, StoreError::NothingToRollback(_)),
        "{error:?}"
    );

    // Rollback from a persisted journal works identically.
    let second = store
        .install(&InstallRequest::new(&source_v2).with_collision(CollisionPolicy::Backup))
        .unwrap();
    assert_eq!(second.backup_path, Some(root.join("-MyMod.0001")));
    let journal = second.journal_json().unwrap();
    assert!(journal.contains("\"action\": \"backup\""));
    let from_journal = InstallOutcome::from_journal_json(&journal).unwrap();
    assert_eq!(from_journal, second);
    let restored = store.rollback_from_journal(&journal).unwrap();
    assert_eq!(restored.action, RollbackAction::RestoredBackup);
    assert_eq!(snapshot_tree(&target), old_snapshot);
    assert!(!root.join("-MyMod.0001").exists());

    // A manually removed target cannot be rolled back.
    let error = store
        .install(&InstallRequest::new(&source_v2).with_collision(CollisionPolicy::Backup))
        .unwrap();
    assert_eq!(error.backup_path, Some(root.join("-MyMod.0001")));
    fs::remove_dir_all(&target).unwrap();
    let error2 = store.rollback(&error).unwrap_err();
    assert!(
        matches!(error2, StoreError::NothingToRollback(ref reason) if reason.contains("no longer exists")),
        "{error2:?}"
    );
    // The backup was not consumed by the failed rollback.
    assert!(root.join("-MyMod.0001").is_dir());
}

fn forged_outcome(
    root: &Path,
    source: &Path,
    name: &str,
    target: &Path,
    action: InstallAction,
    backup: Option<PathBuf>,
) -> InstallOutcome {
    InstallOutcome {
        action,
        dry_run: false,
        root: root.to_path_buf(),
        source: source.to_path_buf(),
        name: name.to_owned(),
        target: target.to_path_buf(),
        backup_path: backup,
        files: Vec::new(),
        metadata: None,
        modinfo: None,
        modtool_comment_inserted: false,
        xml_warnings: Vec::new(),
        leftover_paths: Vec::new(),
    }
}

#[test]
fn rollback_rejects_forged_or_mismatched_outcomes_without_touching_files() {
    let temp = tempdir().unwrap();
    let root = temp.path().join("mods");
    let store = ModStore::new(&root);
    let source = temp.path().join("build/MyMod");
    make_mod(&source, "1400000001", "V1");

    // Unrelated folder in the root and an unrelated backup-looking folder outside it.
    let keep = root.join("KeepMe");
    write_file(&keep.join("precious.txt"), "keep");
    let outside_backup = temp.path().join("-KeepMe.0001");
    write_file(&outside_backup.join("precious.txt"), "outside");
    let other_backup = root.join("-Other.0001");
    write_file(&other_backup.join("precious.txt"), "other");
    let zero_backup = root.join("-KeepMe.0000");
    write_file(&zero_backup.join("precious.txt"), "zero");

    // Backup path outside the root.
    let outcome = forged_outcome(
        &root,
        &source,
        "KeepMe",
        &keep,
        InstallAction::Backup,
        Some(outside_backup.clone()),
    );
    let error = store.rollback(&outcome).unwrap_err();
    assert!(matches!(error, StoreError::InvalidOutcome(_)), "{error:?}");
    assert_eq!(
        fs::read_to_string(keep.join("precious.txt")).unwrap(),
        "keep"
    );
    assert_eq!(
        fs::read_to_string(outside_backup.join("precious.txt")).unwrap(),
        "outside"
    );

    // Backup name for another mod.
    let outcome = forged_outcome(
        &root,
        &source,
        "KeepMe",
        &keep,
        InstallAction::Backup,
        Some(other_backup.clone()),
    );
    let error = store.rollback(&outcome).unwrap_err();
    assert!(matches!(error, StoreError::InvalidOutcome(_)), "{error:?}");
    assert_eq!(
        fs::read_to_string(keep.join("precious.txt")).unwrap(),
        "keep"
    );
    assert_eq!(
        fs::read_to_string(other_backup.join("precious.txt")).unwrap(),
        "other"
    );

    // Slot 0000 is not a valid legacy backup name.
    let outcome = forged_outcome(
        &root,
        &source,
        "KeepMe",
        &keep,
        InstallAction::Backup,
        Some(zero_backup.clone()),
    );
    let error = store.rollback(&outcome).unwrap_err();
    assert!(matches!(error, StoreError::InvalidOutcome(_)), "{error:?}");
    assert_eq!(
        fs::read_to_string(keep.join("precious.txt")).unwrap(),
        "keep"
    );
    assert_eq!(
        fs::read_to_string(zero_backup.join("precious.txt")).unwrap(),
        "zero"
    );

    // Traversal in the mod name.
    let outcome = forged_outcome(
        &root,
        &source,
        "../escape",
        &temp.path().join("escape"),
        InstallAction::Install,
        None,
    );
    let error = store.rollback(&outcome).unwrap_err();
    assert!(matches!(error, StoreError::InvalidOutcome(_)), "{error:?}");
    assert_eq!(
        fs::read_to_string(keep.join("precious.txt")).unwrap(),
        "keep"
    );

    // Target path that does not match root + name.
    let outcome = forged_outcome(
        &root,
        &source,
        "KeepMe",
        &root.join("SomethingElse"),
        InstallAction::Install,
        None,
    );
    let error = store.rollback(&outcome).unwrap_err();
    assert!(matches!(error, StoreError::InvalidOutcome(_)), "{error:?}");
    assert_eq!(
        fs::read_to_string(keep.join("precious.txt")).unwrap(),
        "keep"
    );

    // Backup action with no backup path.
    let outcome = forged_outcome(&root, &source, "KeepMe", &keep, InstallAction::Backup, None);
    let error = store.rollback(&outcome).unwrap_err();
    assert!(matches!(error, StoreError::InvalidOutcome(_)), "{error:?}");
    assert!(keep.is_dir());

    // Replace action with a backup path present.
    let outcome = forged_outcome(
        &root,
        &source,
        "KeepMe",
        &keep,
        InstallAction::Replace,
        Some(root.join("-KeepMe.0001")),
    );
    let error = store.rollback(&outcome).unwrap_err();
    assert!(matches!(error, StoreError::InvalidOutcome(_)), "{error:?}");
    assert!(keep.is_dir());

    // Missing backup folder → nothing to roll back; target stays.
    let outcome = forged_outcome(
        &root,
        &source,
        "KeepMe",
        &keep,
        InstallAction::Backup,
        Some(root.join("-KeepMe.0001")),
    );
    let error = store.rollback(&outcome).unwrap_err();
    assert!(
        matches!(error, StoreError::NothingToRollback(_)),
        "{error:?}"
    );
    assert_eq!(
        fs::read_to_string(keep.join("precious.txt")).unwrap(),
        "keep"
    );

    // Outcome from a different store root.
    let other_root = temp.path().join("other_mods");
    let other_store = ModStore::new(&other_root);
    let other_install = other_store.install(&InstallRequest::new(&source)).unwrap();
    let error = store.rollback(&other_install).unwrap_err();
    assert!(matches!(error, StoreError::InvalidOutcome(_)), "{error:?}");
    assert!(other_root.join("MyMod").is_dir());

    // Dry-run, skip, and already-rolled-back outcomes.
    let dry = store
        .install(&InstallRequest::new(&source).dry_run())
        .unwrap();
    let error = store.rollback(&dry).unwrap_err();
    assert!(
        matches!(error, StoreError::NothingToRollback(_)),
        "{error:?}"
    );
    let fresh = store.install(&InstallRequest::new(&source)).unwrap();
    let skipped = store
        .install(&InstallRequest::new(&source).with_collision(CollisionPolicy::Skip))
        .unwrap();
    assert_eq!(skipped.action, InstallAction::Skip);
    let error = store.rollback(&skipped).unwrap_err();
    assert!(
        matches!(error, StoreError::NothingToRollback(_)),
        "{error:?}"
    );
    assert!(root.join("MyMod").is_dir());
    // Rolling back the real fresh install of MyMod removes MyMod, not KeepMe.
    let rollback = store.rollback(&fresh).unwrap();
    assert_eq!(rollback.action, RollbackAction::RemovedInstalled);
    assert!(!root.join("MyMod").exists());
    assert_eq!(
        fs::read_to_string(keep.join("precious.txt")).unwrap(),
        "keep"
    );
    assert_eq!(
        fs::read_to_string(outside_backup.join("precious.txt")).unwrap(),
        "outside"
    );
}

#[test]
fn rollback_accepts_an_equivalent_root_spelling() {
    let temp = tempdir().unwrap();
    let root = temp.path().join("mods");
    let store = ModStore::new(&root);
    let source = temp.path().join("build/MyMod");
    make_mod(&source, "1400000001", "V1");
    let outcome = store.install(&InstallRequest::new(&source)).unwrap();
    assert!(root.join("MyMod").is_dir());

    // The same directory reached through a different (lexically distinct but
    // canonically equal) path is accepted for rollback.
    let equivalent = ModStore::new(root.join("."));
    let rollback = equivalent.rollback(&outcome).unwrap();
    assert_eq!(rollback.action, RollbackAction::RemovedInstalled);
    assert!(!root.join("MyMod").exists());
    assert!(hidden_entries(&root).is_empty());
}

#[test]
fn preflight_rejects_missing_bad_assets_and_unsafe_names() {
    let temp = tempdir().unwrap();
    let root = temp.path().join("mods");
    let store = ModStore::new(&root);

    // Missing source / non-directory source.
    let error = store
        .plan(&InstallRequest::new(temp.path().join("nope")))
        .unwrap_err();
    assert!(matches!(error, StoreError::SourceMissing(_)), "{error:?}");
    let file_source = temp.path().join("not_a_dir");
    fs::write(&file_source, "x").unwrap();
    let error = store.plan(&InstallRequest::new(&file_source)).unwrap_err();
    assert!(
        matches!(error, StoreError::SourceNotDirectory(_)),
        "{error:?}"
    );

    // Missing assets.xml.
    let no_assets = temp.path().join("build/NoAssets");
    write_file(&no_assets.join("data/config/gui/texts_en.xml"), "<Texts/>");
    let error = store.plan(&InstallRequest::new(&no_assets)).unwrap_err();
    assert!(
        matches!(error, StoreError::MissingAssetsXml(ref path) if path.ends_with("data/config/export/main/asset/assets.xml")),
        "{error:?}"
    );

    // Foreign root.
    let foreign = temp.path().join("build/Foreign");
    write_file(&foreign.join(ASSETS_REL), "<AssetList/>");
    match store.plan(&InstallRequest::new(&foreign)).unwrap_err() {
        StoreError::InvalidAssetsXml(issues) => {
            assert!(issues.iter().any(|issue| issue.code
                == modtool_mods::IssueCode::UnexpectedRoot
                && issue.is_error()));
        }
        other => panic!("unexpected error: {other:?}"),
    }

    // Missing GUID attribute.
    let missing_guid = temp.path().join("build/MissingGuid");
    write_file(
        &missing_guid.join(ASSETS_REL),
        "<ModOps><ModOp Type=\"Replace\" Path=\"/\"/></ModOps>",
    );
    match store.plan(&InstallRequest::new(&missing_guid)).unwrap_err() {
        StoreError::InvalidAssetsXml(issues) => {
            assert!(issues.iter().any(
                |issue| issue.code == modtool_mods::IssueCode::MissingGuid && issue.is_error()
            ));
        }
        other => panic!("unexpected error: {other:?}"),
    }

    // Truncated markup.
    let broken = temp.path().join("build/Broken");
    write_file(
        &broken.join(ASSETS_REL),
        "<ModOps><ModOp GUID=\"1\" Type=\"add\"",
    );
    match store.plan(&InstallRequest::new(&broken)).unwrap_err() {
        StoreError::InvalidAssetsXml(issues) => {
            assert!(issues.iter().any(|issue| issue.is_error()), "{issues:?}");
        }
        other => panic!("unexpected error: {other:?}"),
    }

    // Invalid names.
    let valid = temp.path().join("build/ValidMod");
    make_mod(&valid, "1400000001", "Valid");
    for name in [
        "", "..", "../evil", "a/b", "a\\b", "CON", "NUL.txt", "name.", "name ", ".hidden",
        "-backup",
    ] {
        let error = store
            .plan(&InstallRequest::new(&valid).with_name(name))
            .unwrap_err();
        assert!(
            matches!(error, StoreError::InvalidModName(_)),
            "name {name:?}: {error:?}"
        );
        let error = validate_mod_name(name).unwrap_err();
        assert!(matches!(error, StoreError::InvalidModName(_)));
    }
    for name in ["Valid Mod", "_ValidMod", "My.Mod-2"] {
        let plan = store
            .plan(&InstallRequest::new(&valid).with_name(name))
            .unwrap();
        assert_eq!(plan.name, name);
        assert_eq!(plan.target, root.join(name));
    }
    assert_eq!(validate_mod_name("Valid Mod").unwrap(), "Valid Mod");

    // Unsafe relative paths are rejected by the public validator.
    for raw in ["../evil", "/abs", "C:\\x", "a/../../b", "a/CON", "a/name."] {
        assert!(validate_mod_relative_path(raw).is_err(), "{raw:?}");
    }
    assert!(validate_mod_relative_path("data/config/gui/texts_en.xml").is_ok());

    // Root problems.
    let root_file = temp.path().join("mods_file");
    fs::write(&root_file, "x").unwrap();
    let bad_store = ModStore::new(&root_file);
    let error = bad_store.plan(&InstallRequest::new(&valid)).unwrap_err();
    assert!(
        matches!(error, StoreError::RootNotDirectory(_)),
        "{error:?}"
    );
    let error = ModStore::new("")
        .plan(&InstallRequest::new(&valid))
        .unwrap_err();
    assert!(matches!(error, StoreError::InvalidRoot(_)), "{error:?}");

    // Overlap: installing a destination root's own mod folder onto itself.
    let overlap_root = temp.path().join("overlap/mods");
    let overlap_source = overlap_root.join("MyMod");
    make_mod(&overlap_source, "1400000001", "Old");
    let overlap_store = ModStore::new(&overlap_root);
    let error = overlap_store
        .plan(&InstallRequest::new(&overlap_source).with_collision(CollisionPolicy::Backup))
        .unwrap_err();
    assert!(
        matches!(error, StoreError::SourceTargetOverlap { .. }),
        "{error:?}"
    );
    assert_eq!(
        fs::read_to_string(overlap_source.join(ASSETS_REL)).unwrap(),
        mod_assets("1400000001", "Old")
    );
    assert!(!overlap_root.join("-MyMod.0001").exists());

    // Source is an ancestor of the destination root.
    let ancestor_error = ModStore::new(temp.path().join("nested/mods"))
        .plan(&InstallRequest::new(temp.path()).with_name("child"))
        .unwrap_err();
    assert!(
        matches!(ancestor_error, StoreError::SourceTargetOverlap { .. }),
        "{ancestor_error:?}"
    );
}

#[cfg(windows)]
#[test]
fn symlinks_in_mod_sources_are_rejected() {
    let temp = tempdir().unwrap();
    let root = temp.path().join("mods");
    let store = ModStore::new(&root);
    let source = temp.path().join("build/LinkedMod");
    make_mod(&source, "1400000001", "Linked");
    let outside = temp.path().join("outside");
    write_file(&outside.join("secret.txt"), "secret");
    let link = source.join("data/linked_dir");
    fs::create_dir_all(source.join("data")).unwrap();
    let mut created = std::os::windows::fs::symlink_dir(&outside, &link).is_ok();
    if !created {
        // Directory junctions do not require the symlink privilege on Windows,
        // so fall back to `mklink /J` when a real symlink cannot be created.
        use std::os::windows::process::CommandExt;
        let output = std::process::Command::new("cmd")
            .raw_arg(format!(
                "/C mklink /J \"{}\" \"{}\"",
                link.display(),
                outside.display()
            ))
            .output();
        match &output {
            Ok(output) if output.status.success() => created = true,
            Ok(output) => eprintln!(
                "mklink /J failed: {} {}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            ),
            Err(error) => eprintln!("mklink /J could not run: {error}"),
        }
    }
    if !created {
        eprintln!("skipping reparse-point preflight test: cannot create a symlink or junction");
        return;
    }
    let error = store.plan(&InstallRequest::new(&source)).unwrap_err();
    assert!(
        matches!(error, StoreError::UnsafeEntry { ref path, .. } if path == "data/linked_dir"),
        "{error:?}"
    );
    assert!(!root.exists());
    assert!(outside.join("secret.txt").is_file());
    // Remove only the link itself (never its target) before tempdir cleanup.
    let _ = fs::remove_dir(&link);
    assert!(outside.join("secret.txt").is_file());
}

#[test]
fn metadata_is_preserved_or_generated_as_requested() {
    let temp = tempdir().unwrap();
    let root = temp.path().join("mods");
    let store = ModStore::new(&root);

    // Source with its own legacy tag/desc.
    let legacy = temp.path().join("build/LegacyMod");
    make_mod(&legacy, "1400000001", "Legacy");
    write_file(&legacy.join("modtool.tag"), "[ModTool]\nLegacyType\n");
    write_file(&legacy.join("modtool.desc"), "legacy desc");
    let original_assets = fs::read(legacy.join(ASSETS_REL)).unwrap();

    // No metadata supplied → everything copied byte-for-byte, no comment added.
    let plan = store.plan(&InstallRequest::new(&legacy)).unwrap();
    assert!(plan.metadata.is_none());
    assert!(plan.tag_contents.is_none());
    assert!(plan.desc_contents.is_none());
    assert!(!plan.modtool_comment_inserted);
    let outcome = store.install(&InstallRequest::new(&legacy)).unwrap();
    assert!(!outcome.modtool_comment_inserted);
    let target = root.join("LegacyMod");
    assert_eq!(fs::read(target.join(ASSETS_REL)).unwrap(), original_assets);
    assert_eq!(
        fs::read_to_string(target.join("modtool.tag")).unwrap(),
        "[ModTool]\nLegacyType\n"
    );
    assert_eq!(
        fs::read_to_string(target.join("modtool.desc")).unwrap(),
        "legacy desc"
    );

    // Metadata with content type only: tag regenerated, existing desc kept,
    // comment inserted.
    let outcome = store
        .install(
            &InstallRequest::new(&legacy)
                .with_name("LegacyMod2")
                .with_metadata(ModMetadata::new("Product")),
        )
        .unwrap();
    assert!(outcome.modtool_comment_inserted);
    let target2 = root.join("LegacyMod2");
    assert_eq!(
        fs::read_to_string(target2.join("modtool.tag")).unwrap(),
        "[ModTool]\r\nProduct\r\n\r\nGUIDs used:\r\n1400000001\r\n"
    );
    assert_eq!(
        fs::read_to_string(target2.join("modtool.desc")).unwrap(),
        "legacy desc"
    );
    let upgraded = fs::read_to_string(target2.join(ASSETS_REL)).unwrap();
    assert!(upgraded.contains("<!-- ModTool Product -->"));
    let parsed = ModOpsDocument::parse(&upgraded).unwrap();
    assert!(parsed.is_valid(), "{:?}", parsed.issues());

    // Metadata with description replaces the old desc too.
    let outcome = store
        .install(
            &InstallRequest::new(&legacy)
                .with_name("LegacyMod3")
                .with_metadata(ModMetadata::new("Product").with_description("new desc")),
        )
        .unwrap();
    assert!(outcome.modtool_comment_inserted);
    assert_eq!(
        fs::read_to_string(root.join("LegacyMod3/modtool.desc")).unwrap(),
        "new desc"
    );

    // Metadata on a mod that has no sidecars creates them.
    let fresh = temp.path().join("build/FreshMod");
    make_mod(&fresh, "1400000002", "Fresh");
    let outcome = store
        .install(&InstallRequest::new(&fresh).with_metadata(ModMetadata::new("Trigger")))
        .unwrap();
    assert!(outcome.modtool_comment_inserted);
    let target = root.join("FreshMod");
    assert_eq!(
        fs::read_to_string(target.join("modtool.tag")).unwrap(),
        "[ModTool]\r\nTrigger\r\n\r\nGUIDs used:\r\n1400000002\r\n"
    );
    assert!(!target.join("modtool.desc").exists());
    assert!(
        fs::read_to_string(target.join(ASSETS_REL))
            .unwrap()
            .contains("<!-- ModTool Trigger -->")
    );

    // A pre-existing ModTool comment suppresses insertion (FIXMODTAGS semantics).
    let commented = temp.path().join("build/CommentedMod");
    write_file(
        &commented.join(ASSETS_REL),
        "<?xml version=\"1.0\"?>\n<ModOps>\n<!-- ModTool Legacy -->\n<ModOp GUID=\"1400000003\" Type=\"Replace\" Path=\"/\"><Asset><Values><Standard><GUID>1400000003</GUID><Name>C</Name></Standard></Values></Asset></ModOp>\n</ModOps>\n",
    );
    let plan = store
        .plan(&InstallRequest::new(&commented).with_metadata(ModMetadata::new("NewType")))
        .unwrap();
    assert!(!plan.modtool_comment_inserted);
    let outcome = store
        .install(&InstallRequest::new(&commented).with_metadata(ModMetadata::new("NewType")))
        .unwrap();
    assert!(!outcome.modtool_comment_inserted);
    let installed = fs::read_to_string(root.join("CommentedMod").join(ASSETS_REL)).unwrap();
    assert_eq!(installed.matches("<!-- ModTool ").count(), 1);
    assert!(installed.contains("<!-- ModTool Legacy -->"));
    assert!(!installed.contains("<!-- ModTool NewType -->"));

    // Invalid metadata is rejected before any write.
    for metadata in [
        ModMetadata::new(""),
        ModMetadata::new("   "),
        ModMetadata::new("Bad\nType"),
        ModMetadata::new("Bad\tType"),
        ModMetadata::new("Bad--Type"),
    ] {
        let error = store
            .plan(&InstallRequest::new(&fresh).with_metadata(metadata.clone()))
            .unwrap_err();
        assert!(
            matches!(error, StoreError::Metadata(_)),
            "metadata {metadata:?}: {error:?}"
        );
        let name = format!("BadMeta-{}", metadata.content_type.len());
        let error = store
            .install(
                &InstallRequest::new(&fresh)
                    .with_name(&name)
                    .with_metadata(metadata.clone()),
            )
            .unwrap_err();
        assert!(matches!(error, StoreError::Metadata(_)), "{error:?}");
        assert!(!root.join(&name).exists());
    }
}

#[test]
fn metadata_comment_insertion_preserves_legacy_encoding() {
    let temp = tempdir().unwrap();
    let root = temp.path().join("mods");
    let store = ModStore::new(&root);
    let source = temp.path().join("build/EncodedMod");

    let mut assets: Vec<u8> = Vec::new();
    assets.extend_from_slice(
        b"<?xml version=\"1.0\" encoding=\"ISO-8859-1\"?>\n<ModOps>\n  <ModOp GUID=\"1400000010\" Type=\"Replace\" Path=\"/\">\n    <Asset>\n      <Template>Product</Template>\n      <Values>\n        <Standard>\n          <GUID>1400000010</GUID>\n          <Name>M",
    );
    assets.push(0xFC);
    assets.extend_from_slice(
        b"ller</Name>\n        </Standard>\n      </Values>\n    </Asset>\n  </ModOp>\n</ModOps>\n",
    );
    write_file(&source.join(ASSETS_REL), &assets);
    write_file(&source.join("data/notes.txt"), "Gr");
    let notes = source.join("data/notes.txt");
    let mut notes_bytes = fs::read(&notes).unwrap();
    notes_bytes.push(0xFC);
    fs::write(&notes, notes_bytes).unwrap();

    let outcome = store
        .install(&InstallRequest::new(&source).with_metadata(ModMetadata::new("Product")))
        .unwrap();
    assert!(outcome.modtool_comment_inserted);
    assert!(outcome.xml_warnings.is_empty());
    assert_eq!(
        outcome
            .files
            .iter()
            .find(|f| f.relative_path == ASSETS_REL)
            .unwrap()
            .kind,
        ModFileKind::AssetsXml
    );
    let target = root.join("EncodedMod");
    let installed = fs::read(target.join(ASSETS_REL)).unwrap();
    // The comment was inserted on the tolerant DOM and the file is still
    // encoded as declared (0xFC stays a single Windows-1252 byte).
    assert!(installed.contains(&0xFC));
    assert!(!installed.windows(2).any(|window| window == [0xC3, 0xBC]));
    let text = String::from_utf8_lossy(&installed).into_owned();
    assert!(text.contains("encoding=\"ISO-8859-1\""));
    assert!(text.contains("<!-- ModTool Product -->"));
    let parsed = ModOpsDocument::parse_bytes(&installed).unwrap();
    assert!(parsed.is_valid(), "{:?}", parsed.issues());
    let dom = parsed.document();
    let root_node = dom.root_element().unwrap();
    let asset = dom.descendants_named(root_node, "Asset").next().unwrap();
    assert_eq!(
        dom.path_text(asset, &["Values", "Standard", "Name"])
            .as_deref(),
        Some("M\u{00fc}ller")
    );
    // Binary resources are copied verbatim.
    assert_eq!(
        fs::read(target.join("data/notes.txt")).unwrap(),
        vec![b'G', b'r', 0xFC]
    );
}

#[test]
fn tag_lists_only_standard_guids_in_document_order() {
    let temp = tempdir().unwrap();
    let root = temp.path().join("mods");
    let store = ModStore::new(&root);
    let source = temp.path().join("build/GuidsMod");
    let assets = "<?xml version=\"1.0\"?>\n<ModOps>\n  <!-- ModTool Info -->\n  <ModOp GUID=\"1400000010\" Type=\"Replace\" Path=\"/\"><Asset><Values><Standard><GUID>1400000010</GUID><Name>A</Name></Standard></Values></Asset></ModOp>\n  <ModOp GUID=\"120055\" Type=\"add\" Path=\"/Values/ProductStorageList/ProductList\"><Item><Product>1400000010</Product></Item></ModOp>\n  <ModOp GUID=\"130248\" Type=\"addnextsibling\"><Asset><Values><Standard><GUID>1400000011</GUID><Name>B</Name></Standard></Values></Asset></ModOp>\n</ModOps>\n";
    write_file(&source.join(ASSETS_REL), assets);
    let plan = store
        .plan(&InstallRequest::new(&source).with_metadata(ModMetadata::new("Product")))
        .unwrap();
    assert_eq!(
        plan.guids_used,
        vec![Guid::new(1_400_000_010), Guid::new(1_400_000_011)]
    );
    assert_eq!(
        plan.tag_contents.as_deref(),
        Some("[ModTool]\r\nProduct\r\n\r\nGUIDs used:\r\n1400000010\r\n1400000011\r\n")
    );
    // Existing ModTool comment suppresses insertion.
    assert!(!plan.modtool_comment_inserted);
    let outcome = store
        .install(&InstallRequest::new(&source).with_metadata(ModMetadata::new("Product")))
        .unwrap();
    assert!(!outcome.modtool_comment_inserted);
    assert_eq!(
        fs::read_to_string(root.join("GuidsMod/modtool.tag")).unwrap(),
        "[ModTool]\r\nProduct\r\n\r\nGUIDs used:\r\n1400000010\r\n1400000011\r\n"
    );
}

#[test]
fn duplicate_guid_warnings_do_not_block_install() {
    let temp = tempdir().unwrap();
    let root = temp.path().join("mods");
    let store = ModStore::new(&root);
    let source = temp.path().join("build/DupMod");
    let assets = "<ModOps>\n  <ModOp GUID=\"1400000020\" Type=\"Replace\" Path=\"/\"><Asset><Values><Standard><GUID>1400000020</GUID><Name>A</Name></Standard></Values></Asset></ModOp>\n  <ModOp GUID=\"1400000020\" Type=\"Replace\" Path=\"/\"><Asset><Values><Standard><GUID>1400000020</GUID><Name>B</Name></Standard></Values></Asset></ModOp>\n</ModOps>\n";
    write_file(&source.join(ASSETS_REL), assets);
    let plan = store.plan(&InstallRequest::new(&source)).unwrap();
    assert!(
        plan.xml_warnings
            .iter()
            .any(|issue| issue.code == modtool_mods::IssueCode::DuplicateGuid),
        "{:?}",
        plan.xml_warnings
    );
    let outcome = store.install(&InstallRequest::new(&source)).unwrap();
    assert_eq!(outcome.action, InstallAction::Install);
    assert!(
        outcome
            .xml_warnings
            .iter()
            .any(|issue| issue.code == modtool_mods::IssueCode::DuplicateGuid)
    );
    assert_eq!(
        fs::read(root.join("DupMod").join(ASSETS_REL)).unwrap(),
        assets.as_bytes()
    );
}

#[test]
fn next_backup_path_uses_the_first_free_four_digit_slot() {
    let temp = tempdir().unwrap();
    let root = temp.path().join("mods");
    fs::create_dir_all(&root).unwrap();
    assert_eq!(
        next_backup_path(&root, "MyMod").unwrap(),
        root.join("-MyMod.0001")
    );
    fs::write(root.join("-MyMod.0001"), "x").unwrap();
    fs::create_dir_all(root.join("-MyMod.0002")).unwrap();
    assert_eq!(
        next_backup_path(&root, "MyMod").unwrap(),
        root.join("-MyMod.0003")
    );
    fs::write(root.join("-MyMod.0003"), "x").unwrap();
    fs::write(root.join("-MyMod.0004"), "x").unwrap();
    assert_eq!(
        next_backup_path(&root, "MyMod").unwrap(),
        root.join("-MyMod.0005")
    );
    // Names must be valid mod names.
    let error = next_backup_path(&root, "../evil").unwrap_err();
    assert!(matches!(error, StoreError::InvalidModName(_)), "{error:?}");
}

#[test]
fn end_to_end_compile_install_backup_and_rollback() {
    let temp = tempdir().unwrap();
    let project = temp.path().join("project");
    let build = temp.path().join("build/FlowMod");
    let root = temp.path().join("game/mods");
    let store = ModStore::new(&root);

    let asset_xml = |name: &str| {
        format!(
            "<Asset><Template>Product</Template><Values><Standard><GUID>1400000500</GUID><Name>{name}</Name></Standard><Product><BasePrice>10</BasePrice></Product></Values></Asset>"
        )
    };
    // v1 project: one replace op for a game asset + a new clone asset.
    write_file(
        &project.join("100 [Widget].xml"),
        format!(
            "<ModOps><ModOp GUID=\"100\" Type=\"Replace\" Path=\"/\">{}</ModOp></ModOps>\n",
            asset_xml("WidgetV1")
        ),
    );
    let metadata = ModMetadata::new("Product").with_description("Flow mod");
    let compile_options = CompileOptions::default().with_metadata(metadata.clone());

    // Compile v1 into build/FlowMod.
    let first =
        compile_to_mod_folder_with(&project, &build, &compile_options, &WriteOptions::default())
            .unwrap();
    assert_eq!(
        first.written.files,
        vec![
            "data/config/export/main/asset/assets.xml",
            "modtool.desc",
            "modtool.tag",
        ]
    );
    assert!(first.written.out_dir.join(ASSETS_REL).is_file());

    // Install v1.
    let install_v1 = store.install(&InstallRequest::new(&build)).unwrap();
    assert_eq!(install_v1.action, InstallAction::Install);
    // The compiler already inserted the ModTool comment (metadata was supplied
    // at compile time), so the store does not need to add it again.
    assert!(!install_v1.modtool_comment_inserted);
    let target = root.join("FlowMod");
    let v1_installed = snapshot_tree(&target);
    assert!(
        fs::read_to_string(target.join(ASSETS_REL))
            .unwrap()
            .contains("WidgetV1")
    );
    assert_eq!(
        fs::read_to_string(target.join("modtool.desc")).unwrap(),
        "Flow mod"
    );

    // Update the project, recompile over the build folder, install with backup.
    write_file(
        &project.join("100 [Widget].xml"),
        format!(
            "<ModOps><ModOp GUID=\"100\" Type=\"Replace\" Path=\"/\">{}</ModOp></ModOps>\n",
            asset_xml("WidgetV2")
        ),
    );
    let second = compile_to_mod_folder_with(
        &project,
        &build,
        &compile_options,
        &WriteOptions { overwrite: true },
    )
    .unwrap();
    assert!(second.written.replaced_existing);
    let install_v2 = store
        .install(&InstallRequest::new(&build).with_collision(CollisionPolicy::Backup))
        .unwrap();
    assert_eq!(install_v2.action, InstallAction::Backup);
    let backup = install_v2.backup_path.clone().unwrap();
    assert_eq!(backup, root.join("-FlowMod.0001"));
    assert_eq!(snapshot_tree(&backup), v1_installed);
    assert!(
        fs::read_to_string(target.join(ASSETS_REL))
            .unwrap()
            .contains("WidgetV2")
    );

    // Roll back to v1.
    let rollback = store.rollback(&install_v2).unwrap();
    assert_eq!(rollback.action, RollbackAction::RestoredBackup);
    assert_eq!(snapshot_tree(&target), v1_installed);
    assert!(!backup.exists());
    assert!(!root.join("FlowMod").join("data/config/gui").exists());
    assert_eq!(hidden_entries(&root).len(), 0);
}
