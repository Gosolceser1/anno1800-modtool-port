use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use modtool_core::hash::sha256_file;
use modtool_formats::filedb::FileDbDocument;
use serde_json::Value;
use tempfile::tempdir;

fn fixture_root() -> Option<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../ModTool_5.5/ModTool");
    root.is_dir().then_some(root)
}

fn binary() -> &'static str {
    env!("CARGO_BIN_EXE_modtool")
}

#[test]
fn inspect_and_extract_real_a7t_fixture() {
    let Some(root) = fixture_root() else {
        eprintln!("skipping CLI fixture test: ModTool 5.5 distribution not present");
        return;
    };
    let archive = root.join("res/Sessions/Africa/Africa.a7t");
    let expected_sha = "24514a9738103043f645dd4d064b37587b4cf6db30f6a53f3105d2790629a976";

    let inspect = Command::new(binary())
        .args(["inspect", archive.to_str().unwrap(), "--json"])
        .output()
        .unwrap();
    assert!(
        inspect.status.success(),
        "{}",
        String::from_utf8_lossy(&inspect.stderr)
    );
    let report: Value = serde_json::from_slice(&inspect.stdout).unwrap();
    assert_eq!(report["format"], "rda");
    assert_eq!(report["version"], "2.2");
    assert_eq!(report["block_count"], 1);
    assert_eq!(report["entry_count"], 1);
    assert_eq!(report["entries"][0]["path"], "gamedata.data");
    assert_eq!(report["entries"][0]["size_bytes"], 38_986_837u64);

    let inspect_info = Command::new(binary())
        .args([
            "inspect",
            root.join("res/Sessions/Africa/Africa.a7tinfo")
                .to_str()
                .unwrap(),
            "--json",
        ])
        .output()
        .unwrap();
    assert!(inspect_info.status.success());
    let info: Value = serde_json::from_slice(&inspect_info.stdout).unwrap();
    assert_eq!(info["format"], "filedb");
    assert_eq!(info["version"], 1);
    assert_eq!(info["root_tags"][0], "MapTemplate");
    assert_eq!(info["node_count"], 157);

    let temp = tempdir().unwrap();
    let out = temp.path().join("extracted");
    let manifest = temp.path().join("manifest.json");
    let result = Command::new(binary())
        .args([
            "extract",
            archive.to_str().unwrap(),
            "--out",
            out.to_str().unwrap(),
            "--manifest",
            manifest.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let extracted = out.join("gamedata.data");
    assert_eq!(fs::metadata(&extracted).unwrap().len(), 38_986_837);
    let (_, sha) = sha256_file(&extracted).unwrap();
    assert_eq!(sha, expected_sha);
    let manifest_value: Value = serde_json::from_slice(&fs::read(&manifest).unwrap()).unwrap();
    assert_eq!(manifest_value["schema_version"], 1);
    assert_eq!(manifest_value["source"]["name"], "Africa.a7t");
    assert_eq!(manifest_value["summary"]["entry_count"], 1);
    assert_eq!(manifest_value["summary"]["total_bytes"], 38_986_837u64);
    assert_eq!(manifest_value["entries"][0]["sha256"], expected_sha);
    assert_eq!(manifest_value["format"]["kind"], "rda");

    // A second run without --overwrite must fail before replacing the file.
    let collision = Command::new(binary())
        .args([
            "extract",
            archive.to_str().unwrap(),
            "--out",
            out.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(!collision.status.success());
    let stderr = String::from_utf8_lossy(&collision.stderr);
    assert!(stderr.contains("destination exists"), "{stderr}");

    // Dry-run must not create its output directory.
    let dry_out = temp.path().join("dry");
    let dry = Command::new(binary())
        .args([
            "extract",
            archive.to_str().unwrap(),
            "--out",
            dry_out.to_str().unwrap(),
            "--dry-run",
            "--filter",
            "*.xml",
        ])
        .output()
        .unwrap();
    assert!(
        dry.status.success(),
        "{}",
        String::from_utf8_lossy(&dry.stderr)
    );
    assert!(!dry_out.exists());
    let stdout = String::from_utf8_lossy(&dry.stdout);
    assert!(stdout.contains("nothing written"), "{stdout}");
}

#[test]
fn doctor_json_reports_honest_phase_one_capabilities() {
    let output = Command::new(binary())
        .args(["doctor", "--json"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["tool"]["phase"], "phase-1-read-only");
    assert_eq!(report["capabilities"]["filedb"]["read_versions"][0], 1);
    assert_eq!(report["capabilities"]["rda"]["write"], false);
    assert_eq!(report["capabilities"]["mods"]["modinfo"], true);
    assert_eq!(report["capabilities"]["mods"]["guid_ranges_registry"], true);
    assert_eq!(
        report["capabilities"]["mods"]["annomod_publication_checks"],
        true
    );
}

#[test]
fn filedb_v1_hex_xml_roundtrips_a_real_metadata_file() {
    let Some(root) = fixture_root() else {
        eprintln!("skipping CLI fixture test: ModTool 5.5 distribution not present");
        return;
    };
    // Arctic exercises both ordinary hex values and zero-length attributes
    // (for which the Rust raw XML format adds an explicit marker).
    let input = root.join("res/Sessions/Arctic/Arctic.a7tinfo");
    let temp = tempdir().unwrap();
    let xml = temp.path().join("arctic.xml");
    let output = temp.path().join("arctic.out.a7tinfo");

    let to_xml = Command::new(binary())
        .args([
            "filedb",
            "to-xml",
            input.to_str().unwrap(),
            "--out",
            xml.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        to_xml.status.success(),
        "{}",
        String::from_utf8_lossy(&to_xml.stderr)
    );
    let xml_text = fs::read_to_string(&xml).unwrap();
    assert!(xml_text.contains("<Content>"));
    assert!(xml_text.contains("<MapTemplate>"));
    assert!(xml_text.contains("modtool-empty-attribute"));

    let from_xml = Command::new(binary())
        .args([
            "filedb",
            "from-xml",
            xml.to_str().unwrap(),
            "--out",
            output.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        from_xml.status.success(),
        "{}",
        String::from_utf8_lossy(&from_xml.stderr)
    );
    let original = FileDbDocument::parse(&fs::read(&input).unwrap()).unwrap();
    let rebuilt = FileDbDocument::parse(&fs::read(&output).unwrap()).unwrap();
    assert_eq!(rebuilt.summary().node_count, original.summary().node_count);
    assert_eq!(rebuilt.summary().root_tags, original.summary().root_tags);
    assert_eq!(
        rebuilt.to_hex_xml().unwrap(),
        original.to_hex_xml().unwrap()
    );
}

#[test]
fn filedb_from_xml_can_emit_a_v3_file() {
    let fixture_dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../_research/validation/filedb_v2_v3_fixtures");
    let Some(input) = fs::read_dir(&fixture_dir).ok().and_then(|entries| {
        entries
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .find(|path| {
                path.file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| name.starts_with("v3_"))
            })
    }) else {
        eprintln!("skipping v3 CLI test: retail fixtures not present");
        return;
    };
    let original = FileDbDocument::parse(&fs::read(&input).unwrap()).unwrap();
    assert_eq!(original.version().number(), 3);
    let temp = tempdir().unwrap();
    let xml = temp.path().join("v3.xml");
    fs::write(&xml, original.to_hex_xml().unwrap()).unwrap();
    let output = temp.path().join("rebuilt.a7tinfo");
    let command = Command::new(binary())
        .args([
            "filedb",
            "from-xml",
            xml.to_str().unwrap(),
            "--out",
            output.to_str().unwrap(),
            "--version",
            "3",
        ])
        .output()
        .unwrap();
    assert!(
        command.status.success(),
        "{}",
        String::from_utf8_lossy(&command.stderr)
    );
    let rebuilt = FileDbDocument::parse(&fs::read(&output).unwrap()).unwrap();
    assert_eq!(rebuilt.version().number(), 3);
    assert_eq!(rebuilt.node_count, original.node_count);
}

#[test]
fn assets_catalog_query_and_show_resolve_inherited_templates() {
    let temp = tempdir().unwrap();
    let assets = temp.path().join("assets.xml");
    let catalog = temp.path().join("catalog.json");
    fs::write(
        &assets,
        r#"<AssetList><Groups><Group><Assets>
  <Asset><Template>Product</Template><Values><Standard><GUID>10</GUID><Name>Bread</Name></Standard><Product><BasePrice>10</BasePrice></Product></Values></Asset>
  <Asset><Template>Achievement</Template><Values><Standard><GUID>20</GUID><Name>Winter</Name></Standard></Values></Asset>
  <Asset><BaseAssetGUID>10</BaseAssetGUID><Values><Standard><GUID>11</GUID><Name>Bread Clone</Name></Standard></Values></Asset>
</Assets></Group></Groups></AssetList>"#,
    )
    .unwrap();

    let output = Command::new(binary())
        .args([
            "assets",
            "catalog",
            assets.to_str().unwrap(),
            "--out",
            catalog.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("3 assets"), "{stdout}");
    assert!(stdout.contains("1 inherited, 0 unresolved"), "{stdout}");

    let query = Command::new(binary())
        .args([
            "assets",
            "query",
            catalog.to_str().unwrap(),
            "--effective-template",
            "Product",
            "--json",
        ])
        .output()
        .unwrap();
    assert!(
        query.status.success(),
        "{}",
        String::from_utf8_lossy(&query.stderr)
    );
    let report: Value = serde_json::from_slice(&query.stdout).unwrap();
    assert_eq!(report["schema_version"], 2);
    assert_eq!(report["matched"], 2);
    assert_eq!(report["returned"], 2);
    assert_eq!(report["assets"][0]["guid"], "10");
    assert_eq!(report["assets"][1]["guid"], "11");
    assert_eq!(report["assets"][1]["template"], "");
    assert_eq!(report["assets"][1]["effective_template"], "Product");
    assert_eq!(report["assets"][1]["base_asset_guid"], "10");
    assert_eq!(report["assets"][1]["family"], "product");

    let family = Command::new(binary())
        .args([
            "assets",
            "query",
            catalog.to_str().unwrap(),
            "--family",
            "product",
            "--limit",
            "1",
            "--json",
        ])
        .output()
        .unwrap();
    assert!(family.status.success());
    let report: Value = serde_json::from_slice(&family.stdout).unwrap();
    assert_eq!(report["matched"], 2);
    assert_eq!(report["returned"], 1);
    assert_eq!(report["assets"].as_array().unwrap().len(), 1);

    let raw = temp.path().join("asset-11.xml");
    let show = Command::new(binary())
        .args([
            "assets",
            "show",
            assets.to_str().unwrap(),
            "--guid",
            "11",
            "--out",
            raw.to_str().unwrap(),
            "--json",
        ])
        .output()
        .unwrap();
    assert!(
        show.status.success(),
        "{}",
        String::from_utf8_lossy(&show.stderr)
    );
    let report: Value = serde_json::from_slice(&show.stdout).unwrap();
    assert_eq!(report["effective_template"], "Product");
    assert_eq!(report["template"], "");
    assert_eq!(report["family"], "product");
    assert_eq!(report["base_asset_guid"], "10");
    assert_eq!(report["matched_definitions"], 1);
    let written = fs::read_to_string(&raw).unwrap();
    assert!(written.starts_with("<Asset><BaseAssetGUID>10</BaseAssetGUID>"));
    assert_eq!(report["raw_xml"], written);

    let missing = Command::new(binary())
        .args(["assets", "show", assets.to_str().unwrap(), "--guid", "999"])
        .output()
        .unwrap();
    assert!(!missing.status.success());
    assert!(
        String::from_utf8_lossy(&missing.stderr).contains("no asset definition with GUID"),
        "{}",
        String::from_utf8_lossy(&missing.stderr)
    );
}

fn run_json(args: &[&str]) -> Value {
    let output = Command::new(binary()).args(args).output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn mods_compile_install_backup_and_clone_work_end_to_end() {
    let temp = tempdir().unwrap();
    let project = temp.path().join("project");
    fs::create_dir_all(&project).unwrap();
    fs::write(
        project.join("10 [Bread].xml"),
        r#"<ModOps><ModOp GUID="10" Type="Replace" Path="/"><Asset><Template>Product</Template><Values><Standard><GUID>10</GUID><Name>Bread</Name></Standard><Product><BasePrice>12</BasePrice></Product></Values></Asset></ModOp></ModOps>"#,
    )
    .unwrap();
    fs::write(
        project.join("20 [Winter].xml"),
        r#"<ModOps><ModOp GUID="20" Type="Replace" Path="/"><Asset><Template>Achievement</Template><Values><Standard><GUID>20</GUID><Name>Winter</Name></Standard></Values></Asset></ModOp></ModOps>"#,
    )
    .unwrap();

    let mod_dir = temp.path().join("MyMod");
    let compile = run_json(&[
        "mods",
        "compile",
        project.to_str().unwrap(),
        "--out",
        mod_dir.to_str().unwrap(),
        "--content-type",
        "Product",
        "--description",
        "End-to-end test",
        "--json",
    ]);
    assert_eq!(compile["fragments"], 2);
    assert_eq!(compile["operations"], 2);
    assert_eq!(compile["warnings"], 0);
    assert_eq!(compile["guids_used"][0], "10");
    assert_eq!(compile["guids_used"][1], "20");
    let assets_xml = mod_dir.join("data/config/export/main/asset/assets.xml");
    let compiled = fs::read_to_string(&assets_xml).unwrap();
    assert!(compiled.contains("<!-- START 10 [Bread].xml -->"));
    assert!(compiled.contains("<!-- END 20 [Winter].xml -->"));
    assert!(compiled.contains("<ModOps>") && compiled.contains("</ModOps>"));
    let parsed = modtool_core::asset_xml::Document::parse(&compiled).unwrap();
    assert_eq!(
        parsed
            .descendants_named(parsed.root_element().unwrap(), "ModOp")
            .count(),
        2
    );
    assert_eq!(
        fs::read_to_string(mod_dir.join("modtool.tag")).unwrap(),
        "[ModTool]\r\nProduct\r\n\r\nGUIDs used:\r\n10\r\n20\r\n"
    );
    assert_eq!(
        fs::read_to_string(mod_dir.join("modtool.desc")).unwrap(),
        "End-to-end test"
    );

    let mods_dir = temp.path().join("mods");
    let dry_run = run_json(&[
        "mods",
        "install",
        mod_dir.to_str().unwrap(),
        "--mods-dir",
        mods_dir.to_str().unwrap(),
        "--dry-run",
        "--json",
    ]);
    assert_eq!(dry_run["dry_run"], true);
    assert_eq!(dry_run["action"], "install");
    assert!(!mods_dir.join("MyMod").exists());

    let install = run_json(&[
        "mods",
        "install",
        mod_dir.to_str().unwrap(),
        "--mods-dir",
        mods_dir.to_str().unwrap(),
        "--json",
    ]);
    assert_eq!(install["dry_run"], false);
    assert_eq!(install["action"], "install");
    assert!(mods_dir.join("MyMod").join("modtool.tag").is_file());

    let backup = run_json(&[
        "mods",
        "install",
        mod_dir.to_str().unwrap(),
        "--mods-dir",
        mods_dir.to_str().unwrap(),
        "--collision",
        "backup",
        "--json",
    ]);
    assert_eq!(backup["action"], "backup");
    assert_eq!(backup["dry_run"], false);
    let backup_path = backup["backup_path"].as_str().unwrap();
    assert!(backup_path.ends_with("-MyMod.0001"));
    assert!(mods_dir.join("-MyMod.0001/modtool.tag").is_file());
    assert!(mods_dir.join("MyMod/modtool.tag").is_file());

    let collision = Command::new(binary())
        .args([
            "mods",
            "install",
            mod_dir.to_str().unwrap(),
            "--mods-dir",
            mods_dir.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(!collision.status.success());
    assert!(
        String::from_utf8_lossy(&collision.stderr).contains("already exists")
            || String::from_utf8_lossy(&collision.stderr).contains("exists"),
        "{}",
        String::from_utf8_lossy(&collision.stderr)
    );

    let cloned_path = temp.path().join("clone.xml");
    let clone = run_json(&[
        "mods",
        "clone",
        project.join("10 [Bread].xml").to_str().unwrap(),
        "--old-guid",
        "10",
        "--new-guid",
        "1400000001",
        "--out",
        cloned_path.to_str().unwrap(),
        "--json",
    ]);
    assert_eq!(clone["old_guid"], "10");
    assert_eq!(clone["new_guid"], "1400000001");
    assert_eq!(clone["anchor_guid"], "130248");
    assert_eq!(clone["op_type"], "addNextSibling");
    let cloned = fs::read_to_string(&cloned_path).unwrap();
    assert!(cloned.contains("Type=\"addNextSibling\""));
    assert!(cloned.contains("GUID=\"130248\""));
    assert!(cloned.contains("<GUID>1400000001</GUID>"));
    assert!(cloned.contains("<DefaultLockedState>0</DefaultLockedState>"));
    assert!(cloned.contains("<Name>Bread</Name>"));
    assert!(!cloned.contains("Path=\"/\""));
    let cloned_doc = modtool_core::asset_xml::Document::parse(&cloned).unwrap();
    let root = cloned_doc.root_element().unwrap();
    let assets: Vec<_> = cloned_doc.descendants_named(root, "Asset").collect();
    assert_eq!(assets.len(), 1);
    assert_eq!(
        cloned_doc
            .path_text(assets[0], &["Values", "Standard", "GUID"])
            .as_deref(),
        Some("1400000001")
    );
    assert_eq!(
        cloned_doc.path_text(assets[0], &["Values", "Standard", "ID"]),
        None
    );
    assert_eq!(
        cloned_doc
            .path_text(assets[0], &["Values", "Locked", "DefaultLockedState"])
            .as_deref(),
        Some("0")
    );
}

#[test]
fn assets_validate_reports_typed_diagnostics_and_family_filter() {
    let temp = tempdir().unwrap();
    let assets = temp.path().join("assets.xml");
    fs::write(
        &assets,
        r#"<AssetList><Groups><Group><Assets>
  <Asset><Template>Product</Template><Values><Standard><GUID>10</GUID><Name>Good</Name></Standard><Product><BasePrice>12</BasePrice></Product></Values></Asset>
  <Asset><Template>Product</Template><Values><Standard><GUID>bad</GUID><Name>Broken</Name></Standard><Product><BasePrice>lots</BasePrice></Product></Values></Asset>
  <Asset><Template>Achievement</Template><Values><Standard><GUID>20</GUID><Name>Winter</Name></Standard></Values></Asset>
</Assets></Group></Groups></AssetList>"#,
    )
    .unwrap();

    let report = run_json(&["assets", "validate", assets.to_str().unwrap(), "--json"]);
    assert_eq!(report["assets_checked"], 3);
    assert!(report["errors"].as_u64().unwrap() >= 2);
    let codes: Vec<&str> = report["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|row| row["code"].as_str())
        .collect();
    assert!(codes.contains(&"invalid_guid"), "{codes:?}");
    assert!(codes.contains(&"non_numeric_value"), "{codes:?}");
    assert!(codes.contains(&"unknown_template"), "{codes:?}");
    let broken = report["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["code"] == "non_numeric_value")
        .unwrap();
    assert_eq!(broken["guid"], "bad");
    assert_eq!(broken["path"], "Values/Product/BasePrice");

    let product = run_json(&[
        "assets",
        "validate",
        assets.to_str().unwrap(),
        "--family",
        "product",
        "--json",
    ]);
    assert_eq!(product["assets_checked"], 2);
    assert_eq!(product["errors"], 2);
    assert_eq!(product["warnings"], 0);

    let good = run_json(&[
        "assets",
        "validate",
        assets.to_str().unwrap(),
        "--guid",
        "10",
        "--json",
    ]);
    assert_eq!(good["assets_checked"], 1);
    assert_eq!(good["errors"], 0);
    assert_eq!(good["warnings"], 0);

    let missing = Command::new(binary())
        .args([
            "assets",
            "validate",
            assets.to_str().unwrap(),
            "--guid",
            "999",
        ])
        .output()
        .unwrap();
    assert!(!missing.status.success());
    assert!(
        String::from_utf8_lossy(&missing.stderr).contains("no asset definition with GUID"),
        "{}",
        String::from_utf8_lossy(&missing.stderr)
    );
}

#[test]
fn mods_compile_generates_updated_modinfo_and_checks_guid_ranges() {
    let temp = tempdir().unwrap();
    let project = temp.path().join("project");
    fs::create_dir_all(&project).unwrap();
    // 2000100000 is inside the registered "Vadim" range (2000100000-2000100999);
    // 1400000000 is the legacy ModTool base and belongs to "Pawel Malecki".
    fs::write(
        project.join("10 [Registered].xml"),
        r#"<ModOps><ModOp GUID="191388" Type="addNextSibling"><Asset><Template>GuildhouseItem</Template><Values><Standard><GUID>2000100000</GUID><Name>Registered</Name></Standard></Values></Asset></ModOp></ModOps>"#,
    )
    .unwrap();
    fs::write(
        project.join("20 [Legacy].xml"),
        r#"<ModOps><ModOp GUID="191388" Type="addNextSibling"><Asset><Template>GuildhouseItem</Template><Values><Standard><GUID>1400000000</GUID><Name>Legacy</Name></Standard></Values></Asset></ModOp></ModOps>"#,
    )
    .unwrap();
    let registry =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../_research/guid-ranges/1800-guids.md");
    assert!(registry.is_file(), "GUID range snapshot missing");

    let mod_dir = temp.path().join("ModInfoMod");
    let compile = run_json(&[
        "mods",
        "compile",
        project.to_str().unwrap(),
        "--out",
        mod_dir.to_str().unwrap(),
        "--content-type",
        "Item",
        "--mod-id",
        "modinfo-test-vadim",
        "--mod-version",
        "1.2.3",
        "--mod-name",
        "Modinfo Test",
        "--category",
        "Gameplay",
        "--mod-description",
        "Exercises the updated mod loader metadata.",
        "--creator",
        "Vadim",
        "--load-after",
        "*",
        "--load-after",
        "post-a",
        "--mod-dependency",
        "other-mod",
        "--dlc-dependency",
        "ThePassage:partly",
        "--guid-registry",
        registry.to_str().unwrap(),
        "--json",
    ]);
    assert_eq!(compile["fragments"], 2);
    assert!(
        compile["files"]
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f == "modinfo.json")
    );
    assert_eq!(compile["modinfo"]["mod_id"], "modinfo-test-vadim");
    assert_eq!(compile["modinfo"]["version"], "1.2.3");
    assert_eq!(compile["modinfo"]["creator_name"], "Vadim");
    assert_eq!(compile["modinfo"]["late_phase"], true);
    assert_eq!(
        compile["modinfo"]["load_after_ids"],
        serde_json::json!(["*", "post-a"])
    );
    assert_eq!(compile["guid_registry_loaded"], true);
    let issues: Vec<&str> = compile["guid_issues"]
        .as_array()
        .unwrap()
        .iter()
        .map(|value| value.as_str().unwrap())
        .collect();
    assert!(
        issues
            .iter()
            .any(|issue| issue.contains("1400000000") && issue.contains("Pawel Malecki")),
        "{issues:?}"
    );
    assert!(
        !issues.iter().any(|issue| issue.contains("2000100000")),
        "{issues:?}"
    );

    let written = fs::read_to_string(mod_dir.join("modinfo.json")).unwrap();
    let value: Value = serde_json::from_str(&written).unwrap();
    assert_eq!(value["Anno"], 7);
    assert_eq!(value["Version"], "1.2.3");
    assert_eq!(value["ModID"], "modinfo-test-vadim");
    assert_eq!(value["Category"]["English"], "Gameplay");
    assert_eq!(value["ModName"]["English"], "Modinfo Test");
    assert_eq!(
        value["Description"]["English"],
        "Exercises the updated mod loader metadata."
    );
    assert_eq!(value["CreatorName"], "Vadim");
    assert_eq!(value["LoadAfterIds"], serde_json::json!(["*", "post-a"]));
    assert_eq!(value["ModDependencies"], serde_json::json!(["other-mod"]));
    assert_eq!(
        value["DLCDependencies"],
        serde_json::json!([{ "DLC": "ThePassage", "Dependant": "partly" }])
    );
    // The legacy modtool.tag is still produced alongside modinfo.json.
    assert!(mod_dir.join("modtool.tag").is_file());

    // Installing with modinfo flags writes a generated modinfo.json into the
    // destination (replacing the compiled copy) and reports publication checks.
    let mods_dir = temp.path().join("mods");
    let install = run_json(&[
        "mods",
        "install",
        mod_dir.to_str().unwrap(),
        "--mods-dir",
        mods_dir.to_str().unwrap(),
        "--mod-id",
        "installed-mod-vadim",
        "--mod-name",
        "Installed Mod",
        "--category",
        "Gameplay",
        "--creator",
        "Vadim",
        "--guid-registry",
        registry.to_str().unwrap(),
        "--json",
    ]);
    assert_eq!(install["action"], "install");
    assert_eq!(install["modinfo"]["ModID"], "installed-mod-vadim");
    assert_eq!(install["modinfo"]["CreatorName"], "Vadim");
    let installed_info = fs::read_to_string(mods_dir.join("ModInfoMod/modinfo.json")).unwrap();
    let installed_value: Value = serde_json::from_str(&installed_info).unwrap();
    assert_eq!(installed_value["ModID"], "installed-mod-vadim");
    assert_eq!(installed_value["CreatorName"], "Vadim");
    assert_eq!(installed_value["Anno"], 7);
    assert!(mods_dir.join("ModInfoMod/modtool.tag").is_file());
    assert!(
        mods_dir
            .join("ModInfoMod/data/config/export/main/asset/assets.xml")
            .is_file()
    );

    // Invalid metadata fails with the documented rule.
    let bad_dir = temp.path().join("BadModInfo");
    let bad = Command::new(binary())
        .args([
            "mods",
            "compile",
            project.to_str().unwrap(),
            "--out",
            bad_dir.to_str().unwrap(),
            "--mod-id",
            "bad-vadim",
            "--mod-name",
            "Bad",
            "--category",
            "Gameplay",
            "--mod-version",
            "1",
        ])
        .output()
        .unwrap();
    assert!(!bad.status.success());
    assert!(
        String::from_utf8_lossy(&bad.stderr)
            .contains("Version must have three numbers MAJOR.Minor.patch"),
        "{}",
        String::from_utf8_lossy(&bad.stderr)
    );
    assert!(!bad_dir.exists());
}

#[test]
fn mods_check_validates_modinfo_modops_and_guid_ranges() {
    let temp = tempdir().unwrap();
    let project = temp.path().join("project");
    fs::create_dir_all(&project).unwrap();
    fs::write(
        project.join("new.xml"),
        r#"<ModOps><ModOp GUID="191388" Type="addNextSibling"><Asset><Template>GuildhouseItem</Template><Values><Standard><GUID>2000100000</GUID><Name>Test</Name></Standard></Values></Asset></ModOp></ModOps>"#,
    )
    .unwrap();
    let registry =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../_research/guid-ranges/1800-guids.md");
    let mod_dir = temp.path().join("CheckedMod");
    let compile = run_json(&[
        "mods",
        "compile",
        project.to_str().unwrap(),
        "--out",
        mod_dir.to_str().unwrap(),
        "--mod-id",
        "check-test-vadim",
        "--mod-name",
        "Check Test",
        "--category",
        "Items",
        "--creator",
        "Vadim",
        "--json",
    ]);
    assert_eq!(compile["guid_issues"].as_array().unwrap().len(), 0);
    let check = run_json(&[
        "mods",
        "check",
        mod_dir.to_str().unwrap(),
        "--guid-registry",
        registry.to_str().unwrap(),
        "--json",
    ]);
    assert_eq!(check["findings"].as_array().unwrap().len(), 0, "{check}");
    assert_eq!(check["operations"], 1);
    assert_eq!(check["guids_used"][0], 2_000_100_000u32);
    assert_eq!(check["modinfo"]["ModID"], "check-test-vadim");

    // A modern-only ModOp attribute and a legacy 1.4e9 GUID fail the check.
    let bad_dir = temp.path().join("BadCheckedMod");
    let bad_assets = bad_dir.join("data/config/export/main/asset/assets.xml");
    fs::create_dir_all(bad_assets.parent().unwrap()).unwrap();
    fs::write(
        &bad_assets,
        r#"<ModOps><ModOp GUID="191388" Type="addNextSibling"><Asset><Template>GuildhouseItem</Template><Values><Standard><GUID>1400000000</GUID><Name>Legacy</Name></Standard></Values></Asset></ModOp><ModOp Replace="Standard/Name"><Name>x</Name></ModOp></ModOps>"#,
    )
    .unwrap();
    fs::write(
        bad_dir.join("modinfo.json"),
        r#"{"Anno":7,"Version":"1.0.0","ModID":"bad-check-vadim","Category":{"English":"Items"},"ModName":{"English":"Bad Check"},"CreatorName":"Vadim"}"#,
    )
    .unwrap();
    let bad = Command::new(binary())
        .args([
            "mods",
            "check",
            bad_dir.to_str().unwrap(),
            "--guid-registry",
            registry.to_str().unwrap(),
            "--json",
        ])
        .output()
        .unwrap();
    assert!(!bad.status.success());
    assert!(
        String::from_utf8_lossy(&bad.stderr).contains("mod check failed"),
        "{}",
        String::from_utf8_lossy(&bad.stderr)
    );
    let report: Value = serde_json::from_slice(&bad.stdout).unwrap();
    let findings = report["findings"].as_array().unwrap();
    assert!(findings.iter().any(|finding| {
        finding["code"] == "guid_policy"
            && finding["message"]
                .as_str()
                .unwrap()
                .contains("Pawel Malecki")
    }));
    assert!(
        findings
            .iter()
            .any(|finding| finding["code"] == "short_op_1800")
    );
    assert!(
        report["guids_used"]
            .as_array()
            .unwrap()
            .contains(&serde_json::json!(1_400_000_000u32))
    );
}

#[test]
fn mods_check_flags_warnings_as_errors_no_guidranges_and_summary() {
    let temp = tempdir().unwrap();
    let root = temp.path().join("FlagsMod");
    let assets = root.join("data/config/export/main/asset/assets.xml");
    fs::create_dir_all(assets.parent().unwrap()).unwrap();
    // 1337480000 is unregistered in the live snapshot (between the
    // Mensmaximus/Lethani rows); 2001000500 is personal-use; 1400000000 is
    // registered to Pawel Malecki.
    let write_assets = |guid: u32| {
        fs::write(
            &assets,
            format!(
                r#"<ModOps><ModOp GUID="191388" Type="addNextSibling"><Asset><Template>GuildhouseItem</Template><Values><Standard><GUID>{guid}</GUID><Name>Test</Name></Standard></Values></Asset></ModOp></ModOps>"#
            ),
        )
        .unwrap();
    };
    write_assets(1_337_480_000);
    fs::write(
        root.join("modinfo.json"),
        r#"{"Anno":7,"Version":"1.0.0","ModID":"flags-mod-vadim","Category":{"English":"Items"},"ModName":{"English":"Flags Mod"},"CreatorName":"Vadim","DLCDependencies":[{"DLC":"Seatower","Dependant":"partly"}]}"#,
    )
    .unwrap();
    // Warning-only resource path (uppercase letters and a space).
    fs::write(root.join("data/config/Bad Name.txt"), b"x").unwrap();
    let registry =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../_research/guid-ranges/1800-guids.md");
    assert!(registry.is_file(), "GUID range snapshot missing");

    // Default offline check without a registry: warnings do not fail, JSON
    // carries a summary with error/warning counts, completeness and mode.
    let check = run_json(&["mods", "check", root.to_str().unwrap(), "--json"]);
    assert_eq!(check["summary"]["errors"], 0, "{check}");
    assert!(
        check["summary"]["warnings"].as_u64().unwrap() >= 2,
        "{check}"
    );
    assert_eq!(check["summary"]["complete"], false);
    assert_eq!(check["summary"]["warnings_as_errors"], false);
    assert_eq!(check["summary"]["guid_registry"], "not loaded");
    assert_eq!(check["complete"], false);
    assert!(!check["skipped"].as_array().unwrap().is_empty());
    let codes: Vec<&str> = check["findings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|finding| finding["code"].as_str().unwrap())
        .collect();
    assert!(codes.contains(&"path_format"), "{codes:?}");
    assert!(codes.contains(&"modinfo_dlc_invalid"), "{codes:?}");
    assert!(!codes.contains(&"guid_policy"), "{codes:?}");

    // Live registry: the unregistered safe-range GUID fails the check.
    let live = Command::new(binary())
        .args([
            "mods",
            "check",
            root.to_str().unwrap(),
            "--guid-registry",
            registry.to_str().unwrap(),
            "--json",
        ])
        .output()
        .unwrap();
    assert!(!live.status.success());
    assert!(
        String::from_utf8_lossy(&live.stderr).contains("mod check failed"),
        "{}",
        String::from_utf8_lossy(&live.stderr)
    );
    let live_report: Value = serde_json::from_slice(&live.stdout).unwrap();
    assert_eq!(live_report["summary"]["errors"], 1, "{live_report}");
    assert_eq!(live_report["summary"]["guid_registry"], "loaded");
    assert!(live_report["findings"].as_array().unwrap().iter().any(|f| {
        f["code"] == "guid_policy" && f["message"].as_str().unwrap().contains("unregistered")
    }));

    // --no-guidranges uses the bundled snapshot: unregistered GUIDs absent
    // from the snapshot are skipped (no error), known checks still run.
    let bundled = run_json(&[
        "mods",
        "check",
        root.to_str().unwrap(),
        "--no-guidranges",
        "--json",
    ]);
    assert_eq!(bundled["summary"]["errors"], 0, "{bundled}");
    assert_eq!(bundled["summary"]["guid_registry"], "bundled");
    assert_eq!(bundled["summary"]["complete"], false);
    assert!(
        bundled["skipped"]
            .as_array()
            .unwrap()
            .iter()
            .any(|reason| reason.as_str().unwrap().contains("guid-snapshot")),
        "{bundled}"
    );
    assert!(
        !bundled["findings"]
            .as_array()
            .unwrap()
            .iter()
            .any(|finding| finding["code"] == "guid_policy"),
        "{bundled}"
    );

    // --warnings-as-errors fails on the remaining warnings.
    let strict = Command::new(binary())
        .args([
            "mods",
            "check",
            root.to_str().unwrap(),
            "--no-guidranges",
            "--warnings-as-errors",
            "--json",
        ])
        .output()
        .unwrap();
    assert!(!strict.status.success());
    let strict_err = String::from_utf8_lossy(&strict.stderr);
    assert!(strict_err.contains("mod check failed"), "{strict_err}");
    assert!(
        strict_err.contains("warnings treated as errors"),
        "{strict_err}"
    );
    let strict_report: Value = serde_json::from_slice(&strict.stdout).unwrap();
    assert_eq!(strict_report["summary"]["errors"], 0);
    assert!(strict_report["summary"]["warnings"].as_u64().unwrap() >= 2);
    assert_eq!(strict_report["summary"]["warnings_as_errors"], true);

    // --no-guidranges and --guid-registry are mutually exclusive.
    let conflict = Command::new(binary())
        .args([
            "mods",
            "check",
            root.to_str().unwrap(),
            "--no-guidranges",
            "--guid-registry",
            registry.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(!conflict.status.success());
    assert!(
        String::from_utf8_lossy(&conflict.stderr).contains("cannot be used with"),
        "{}",
        String::from_utf8_lossy(&conflict.stderr)
    );

    // Known reservations and personal-use GUIDs still fail in bundled mode.
    write_assets(2_001_000_500);
    let personal = Command::new(binary())
        .args([
            "mods",
            "check",
            root.to_str().unwrap(),
            "--no-guidranges",
            "--json",
        ])
        .output()
        .unwrap();
    assert!(!personal.status.success());
    let personal_report: Value = serde_json::from_slice(&personal.stdout).unwrap();
    assert!(
        personal_report["findings"]
            .as_array()
            .unwrap()
            .iter()
            .any(|finding| finding["code"] == "guid_policy"
                && finding["message"]
                    .as_str()
                    .unwrap()
                    .contains("personal-use"))
    );

    write_assets(1_400_000_000);
    let known = Command::new(binary())
        .args([
            "mods",
            "check",
            root.to_str().unwrap(),
            "--no-guidranges",
            "--json",
        ])
        .output()
        .unwrap();
    assert!(!known.status.success());
    let known_report: Value = serde_json::from_slice(&known.stdout).unwrap();
    assert!(
        known_report["findings"]
            .as_array()
            .unwrap()
            .iter()
            .any(|finding| finding["code"] == "guid_policy"
                && finding["message"]
                    .as_str()
                    .unwrap()
                    .contains("Pawel Malecki"))
    );
}
