//! Integration tests for the `modtool features` command group (split-assets,
//! export-templates, icons-scan, icons-library, mods-list, settings-show).
//! All inputs are synthetic temp fixtures; shipped files are only read.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::Value;
use tempfile::tempdir;

fn binary() -> &'static str {
    env!("CARGO_BIN_EXE_modtool")
}

fn fixture_root() -> Option<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../ModTool_5.5/ModTool");
    root.is_dir().then_some(root)
}

fn write_file(path: &Path, content: impl AsRef<[u8]>) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, content).unwrap();
}

fn s(path: &Path) -> &str {
    path.to_str().unwrap()
}

fn run(args: &[&str]) -> Output {
    Command::new(binary()).args(args).output().unwrap()
}

fn run_ok(args: &[&str]) -> Output {
    let output = run(args);
    assert!(
        output.status.success(),
        "command failed: {args:?}\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    output
}

fn run_err(args: &[&str]) -> String {
    let output = run(args);
    assert!(
        !output.status.success(),
        "command unexpectedly succeeded: {args:?}\nstdout: {}",
        String::from_utf8_lossy(&output.stdout)
    );
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn json_stdout(output: &Output) -> Value {
    serde_json::from_slice(&output.stdout).unwrap_or_else(|error| {
        panic!(
            "stdout is not JSON ({error}): {}",
            String::from_utf8_lossy(&output.stdout)
        )
    })
}

const SPLIT_TEMPLATES: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<Templates>
  <Group>
    <Name>TestTemplates</Name>
    <Template>
      <Name>Guildhouse</Name>
      <Properties>
        <Standard>
          <Comments />
          <InfoDescription>0</InfoDescription>
          <Version>main</Version>
        </Standard>
        <Building>
          <AssociatedRegions>Colony01</AssociatedRegions>
        </Building>
      </Properties>
    </Template>
    <Template>
      <Name>Product</Name>
      <Properties>
        <Standard>
          <Version>main</Version>
        </Standard>
        <Product>
          <Name />
        </Product>
      </Properties>
    </Template>
  </Group>
</Templates>
"#;

const SPLIT_PROPERTIES: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<Properties>
  <Groups>
    <Group>
      <DefaultValues>
        <Standard>
          <Comments />
          <InfoDescription>0</InfoDescription>
          <Version>main</Version>
        </Standard>
        <TextPool>
          <Text>0</Text>
        </TextPool>
      </DefaultValues>
      <Name>Default</Name>
    </Group>
  </Groups>
</Properties>
"#;

const SPLIT_TEXTS: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<TextExport>
  <Texts>
    <Text><GUID>1001</GUID><Text>Guildhouse Name</Text></Text>
    <Text><GUID>1003</GUID><Text>Product Name</Text></Text>
  </Texts>
</TextExport>
"#;

const SPLIT_ASSETS: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<Assets>
  <Asset>
    <Template>Guildhouse</Template>
    <Values>
      <Standard>
        <GUID>1001</GUID>
        <Name>guild_origin</Name>
        <InfoDescription>1002</InfoDescription>
        <Version>custom</Version>
      </Standard>
      <Building>
        <AssociatedRegions>Colony01</AssociatedRegions>
      </Building>
    </Values>
  </Asset>
  <Asset>
    <Template>Product</Template>
    <Values>
      <Standard>
        <GUID>1003</GUID>
        <Name>product_origin</Name>
        <InfoDescription>1004</InfoDescription>
        <Version>custom</Version>
      </Standard>
      <Product>
        <Name>1005</Name>
      </Product>
    </Values>
  </Asset>
</Assets>
"#;

const TEMPLATE_COMMENT_TEXTS: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<TextExport>
  <Texts>
    <Text><GUID>Guildhouse</GUID><Text>Guildhouse Name</Text></Text>
    <Text><GUID>Product</GUID><Text>Product Name</Text></Text>
  </Texts>
</TextExport>
"#;

fn write_split_sources(source: &Path) -> (PathBuf, PathBuf, PathBuf, PathBuf) {
    let assets = source.join("assets.xml");
    let templates = source.join("templates.xml");
    let properties = source.join("properties.xml");
    let texts = source.join("texts_english.xml");
    write_file(&assets, SPLIT_ASSETS);
    write_file(&templates, SPLIT_TEMPLATES);
    write_file(&properties, SPLIT_PROPERTIES);
    write_file(&texts, SPLIT_TEXTS);
    (assets, templates, properties, texts)
}

#[test]
fn split_assets_runs_asset_split_and_guards_outputs() {
    let temp = tempdir().unwrap();
    let source = temp.path().join("source");
    let (assets, templates, properties, texts) = write_split_sources(&source);
    let app = temp.path().join("app");
    write_file(&app.join("bin/assetsplit.txt"), "Guildhouse\n");
    let out = temp.path().join("out");

    let output = run_ok(&[
        "features",
        "split-assets",
        "--assets",
        s(&assets),
        "--templates",
        s(&templates),
        "--properties",
        s(&properties),
        "--texts",
        s(&texts),
        "--out",
        s(&out),
        "--app-dir",
        s(&app),
        "--json",
    ]);
    let report = json_stdout(&output);
    assert_eq!(report["dry_run"], false);
    assert_eq!(report["template_count"], 1);
    assert_eq!(report["template_list"]["kind"], "default");
    assert!(
        report["template_list_file"]
            .as_str()
            .unwrap()
            .ends_with("assetsplit.txt"),
        "{report}"
    );
    assert!(report["assets_dir"].as_str().unwrap().ends_with("Assets"));
    assert_eq!(report["summary"]["assets_scanned"], 2);
    assert_eq!(report["summary"]["assets_matched"], 1);
    assert_eq!(report["summary"]["extracted_top_level"], 1);
    assert_eq!(report["base_asset_folder_removed"], true);

    let gamehouse_dir = out.join("Assets/Guildhouse");
    let files: Vec<PathBuf> = fs::read_dir(&gamehouse_dir)
        .expect("Guildhouse output folder")
        .map(|entry| entry.unwrap().path())
        .collect();
    assert_eq!(files.len(), 1, "{files:?}");
    assert!(files[0].to_string_lossy().contains("1001"), "{files:?}");
    let wrapper = fs::read_to_string(&files[0]).unwrap();
    assert!(wrapper.contains("<Template>Guildhouse</Template>"));
    assert!(!out.join("Assets/BaseAssetGUID").exists());

    // A non-empty output folder aborts without --overwrite.
    let stderr = run_err(&[
        "features",
        "split-assets",
        "--assets",
        s(&assets),
        "--templates",
        s(&templates),
        "--properties",
        s(&properties),
        "--out",
        s(&out),
        "--app-dir",
        s(&app),
    ]);
    assert!(stderr.contains("not empty"), "{stderr}");
    assert!(stderr.contains("--overwrite"), "{stderr}");

    // Explicit template list + option switches + --overwrite replaces <out>/Assets.
    let filter = temp.path().join("filter.txt");
    write_file(&filter, "Product\n");
    let output = run_ok(&[
        "features",
        "split-assets",
        "--assets",
        s(&assets),
        "--templates",
        s(&templates),
        "--properties",
        s(&properties),
        "--texts",
        s(&texts),
        "--out",
        s(&out),
        "--template-list",
        s(&filter),
        "--no-subfolders",
        "--no-fixes",
        "--no-comments",
        "--overwrite",
        "--json",
    ]);
    let report = json_stdout(&output);
    assert_eq!(report["template_count"], 1);
    assert_eq!(report["template_list"]["kind"], "file");
    assert_eq!(report["summary"]["assets_matched"], 1);
    assert_eq!(report["summary"]["extracted_top_level"], 1);
    assert_eq!(report["base_asset_folder_removed"], true);
    assert!(!out.join("Assets/Guildhouse").exists());
    let flat: Vec<PathBuf> = fs::read_dir(out.join("Assets"))
        .unwrap()
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.is_file())
        .collect();
    assert!(
        flat.iter()
            .any(|path| path.to_string_lossy().contains("1003")),
        "{flat:?}"
    );
    assert!(!out.join("Assets/BaseAssetGUID").exists());

    // Dry run writes nothing and validates paths.
    let dry_out = temp.path().join("dry-out");
    let output = run_ok(&[
        "features",
        "split-assets",
        "--assets",
        s(&assets),
        "--templates",
        s(&templates),
        "--properties",
        s(&properties),
        "--out",
        s(&dry_out),
        "--app-dir",
        s(&app),
        "--dry-run",
        "--json",
    ]);
    let planned = json_stdout(&output);
    assert_eq!(planned["dry_run"], true);
    assert_eq!(planned["written"], false);
    assert_eq!(planned["subfolders"], true);
    assert!(planned["assets_dir"].as_str().unwrap().ends_with("Assets"));
    assert!(!dry_out.exists());

    let output = run_ok(&[
        "features",
        "split-assets",
        "--assets",
        s(&assets),
        "--templates",
        s(&templates),
        "--properties",
        s(&properties),
        "--out",
        s(&dry_out),
        "--app-dir",
        s(&app),
        "--dry-run",
    ]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("dry run: nothing written"), "{stdout}");
    assert!(!dry_out.exists());

    // Missing input.
    let stderr = run_err(&[
        "features",
        "split-assets",
        "--assets",
        s(&temp.path().join("missing.xml")),
        "--templates",
        s(&templates),
        "--properties",
        s(&properties),
        "--out",
        s(&out),
        "--app-dir",
        s(&app),
    ]);
    assert!(stderr.contains("assets file not found"), "{stderr}");

    // Output inside the explicit --app-dir input tree is refused.
    let stderr = run_err(&[
        "features",
        "split-assets",
        "--assets",
        s(&assets),
        "--templates",
        s(&templates),
        "--properties",
        s(&properties),
        "--out",
        s(&app),
        "--app-dir",
        s(&app),
        "--overwrite",
    ]);
    assert!(
        stderr.contains("refusing to write into the input app tree"),
        "{stderr}"
    );
    assert!(!app.join("Assets").exists());
    assert!(assets.is_file(), "input files stay untouched");

    // Template list selection is required when --app-dir is omitted.
    let stderr = run_err(&[
        "features",
        "split-assets",
        "--assets",
        s(&assets),
        "--templates",
        s(&templates),
        "--properties",
        s(&properties),
        "--out",
        s(&temp.path().join("out2")),
    ]);
    assert!(stderr.contains("--app-dir"), "{stderr}");
    assert!(stderr.contains("--template-list"), "{stderr}");
}

#[test]
fn export_templates_writes_comment_annotated_templates() {
    let temp = tempdir().unwrap();
    let templates = temp.path().join("templates.xml");
    write_file(&templates, SPLIT_TEMPLATES);
    let texts = temp.path().join("texts_english.xml");
    write_file(&texts, TEMPLATE_COMMENT_TEXTS);
    let out = temp.path().join("out");

    let output = run_ok(&[
        "features",
        "export-templates",
        s(&templates),
        "--out",
        s(&out),
        "--texts",
        s(&texts),
        "--json",
    ]);
    let report = json_stdout(&output);
    assert_eq!(report["dry_run"], false);
    assert_eq!(report["templates_written"], 2);
    // Guildhouse, Product and `<InfoDescription>0</InfoDescription>` (TEXTFORID("0")
    // is empty, which differs from the raw "0" and inserts an empty comment).
    assert_eq!(report["comments_inserted"], 3);
    let templates_dir = out.join("Templates");
    assert_eq!(report["templates_dir"].as_str().unwrap(), s(&templates_dir));
    let guildhouse = fs::read_to_string(templates_dir.join("Guildhouse.xml")).unwrap();
    assert!(guildhouse.contains("<Name>Guildhouse</Name>"));
    assert!(guildhouse.contains("<!-- Guildhouse Name -->"));
    let product = fs::read_to_string(templates_dir.join("Product.xml")).unwrap();
    assert!(product.contains("<!-- Product Name -->"));
    assert!(product.contains("<Name/>") || product.contains("<Name />"));

    // Existing output requires --overwrite.
    let stderr = run_err(&[
        "features",
        "export-templates",
        s(&templates),
        "--out",
        s(&out),
    ]);
    assert!(stderr.contains("not empty"), "{stderr}");
    run_ok(&[
        "features",
        "export-templates",
        s(&templates),
        "--out",
        s(&out),
        "--overwrite",
    ]);

    // Dry run writes nothing.
    let dry_out = temp.path().join("dry-out");
    let output = run_ok(&[
        "features",
        "export-templates",
        s(&templates),
        "--out",
        s(&dry_out),
        "--dry-run",
        "--json",
    ]);
    let planned = json_stdout(&output);
    assert_eq!(planned["dry_run"], true);
    assert_eq!(planned["written"], false);
    assert!(!dry_out.exists());

    // Missing templates file.
    let stderr = run_err(&[
        "features",
        "export-templates",
        s(&temp.path().join("missing.xml")),
        "--out",
        s(&temp.path().join("out2")),
    ]);
    assert!(stderr.contains("templates file not found"), "{stderr}");

    // A DTD is refused by the tolerant parser -> export error.
    let dtd = temp.path().join("dtd.xml");
    write_file(
        &dtd,
        "<!DOCTYPE Templates [<!ENTITY x \"boom\">]><Templates></Templates>",
    );
    let stderr = run_err(&[
        "features",
        "export-templates",
        s(&dtd),
        "--out",
        s(&temp.path().join("out-dtd")),
    ]);
    assert!(stderr.contains("cannot export templates"), "{stderr}");

    // An output folder that contains the input file is refused.
    let contained_out = temp.path().join("contained");
    let contained_input = contained_out.join("Templates/templates.xml");
    write_file(&contained_input, SPLIT_TEMPLATES);
    let stderr = run_err(&[
        "features",
        "export-templates",
        s(&contained_input),
        "--out",
        s(&contained_out),
        "--overwrite",
    ]);
    assert!(
        stderr.contains("refusing to write into the input tree"),
        "{stderr}"
    );
    assert!(stderr.contains("contains input"), "{stderr}");
    assert!(contained_input.is_file(), "input file stays untouched");
}

fn factory_xml_a() -> &'static str {
    r#"<ModOps>
      <ModOp GUID="1" Type="Replace" Path="/">
        <Asset>
          <Template>FactoryBuilding7</Template>
          <Values>
            <Standard>
              <GUID>200</GUID>
              <IconFilename>data/modgraphics/icons/icon_a.png</IconFilename>
            </Standard>
            <Building><AssociatedRegions>Moderate;Arctic</AssociatedRegions></Building>
            <FactoryBase>
              <FactoryInputs>
                <Item><Product>1010017</Product></Item>
                <Item><Product>1010205</Product></Item>
              </FactoryInputs>
              <FactoryOutputs>
                <Item><Product>1010258</Product></Item>
              </FactoryOutputs>
            </FactoryBase>
            <FreeAreaProductivity><FreeAreaType>Lumberjack</FreeAreaType></FreeAreaProductivity>
          </Values>
        </Asset>
        <ModTool><ModToolProductionChain>2000000099</ModToolProductionChain></ModTool>
      </ModOp>
    </ModOps>"#
}

fn factory_xml_unsupported() -> &'static str {
    r#"<ModOps><ModOp GUID="3" Type="addNextSibling"><Asset><Template>Product</Template><Values><Standard><GUID>310</GUID></Standard><Product><AssociatedRegion>Colony01</AssociatedRegion></Product><FactoryBase><FactoryInputs><Item><Product>1010234</Product></Item></FactoryInputs><FactoryOutputs><Item><Product>1010261</Product></Item></FactoryOutputs></FactoryBase></Values></Asset></ModOp></ModOps>"#
}

fn setup_scan_app(temp: &tempfile::TempDir) -> PathBuf {
    let app = temp.path().join("app");
    let editor_files = app.join("EditorFiles");
    write_file(
        &app.join("modgraphics/data/modgraphics/icons/icon_a.png"),
        b"PNG-ICON-A",
    );
    write_file(
        &editor_files.join("_tFactoriesMODs/200 [Factory_MOD].xml"),
        factory_xml_a(),
    );
    write_file(
        &editor_files.join("_tAll/310 [Incompat_MOD].xml"),
        factory_xml_unsupported(),
    );
    write_file(
        &editor_files.join("_tFactoriesMODs/xml.list"),
        "200 [Factory_MOD].xml\r\n310 [Incompat_MOD].xml\r\n400 [Missing_MOD].xml\r\n../evil.xml\r\n",
    );
    app
}

#[test]
fn icons_scan_populates_dictionaries_from_editor_files() {
    let temp = tempdir().unwrap();
    let app = setup_scan_app(&temp);
    let unsupported = temp.path().join("res/unsupported.guid");
    write_file(&unsupported, "310\n");

    let output = run_ok(&[
        "features",
        "icons-scan",
        "--app-dir",
        s(&app),
        "--folder",
        "_tFactoriesMods",
        "--unsupported",
        s(&unsupported),
        "--json",
    ]);
    let report = json_stdout(&output);
    assert_eq!(report["unsupported_guids"], 1);
    let folder = &report["folders"][0];
    assert_eq!(folder["folder"], "_tFactoriesMods");
    assert_eq!(folder["source"]["kind"], "xml_list");
    assert_eq!(folder["entries"], 4);
    assert_eq!(folder["rejected_entries"], 1);
    assert_eq!(folder["xml_open_failures"], 1);
    assert_eq!(folder["scanned"], 2);
    assert_eq!(folder["production_chain_icons"], 1);
    assert_eq!(folder["regions_updated"], 2);
    assert_eq!(folder["inputs_updated"], 2);
    assert_eq!(folder["outputs_updated"], 1);
    assert_eq!(folder["free_area_types_added"], 1);

    let library = &report["library"];
    let icons = library["icons"].as_array().unwrap();
    assert_eq!(icons.len(), 1);
    assert_eq!(icons[0]["guid"], "2000000099");
    assert!(
        icons[0]["path"].as_str().unwrap().ends_with("icon_a.png"),
        "{icons:?}"
    );
    let regions: Vec<(&str, &str)> = library["regions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| {
            (
                row["guid"].as_str().unwrap(),
                row["region"].as_str().unwrap(),
            )
        })
        .collect();
    assert!(regions.contains(&("200", "Moderate;Arctic")), "{regions:?}");
    assert!(regions.contains(&("310", "Colony01")), "{regions:?}");
    let inputs: Vec<(&str, &str)> = library["inputs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| {
            (
                row["guid"].as_str().unwrap(),
                row["inputs"].as_str().unwrap(),
            )
        })
        .collect();
    assert!(inputs.contains(&("200", "1010017;1010205")), "{inputs:?}");
    assert!(inputs.contains(&("310", "1010234;000000")), "{inputs:?}");
    let outputs: Vec<(&str, &str)> = library["outputs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| {
            (
                row["product"].as_str().unwrap(),
                row["producers"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(outputs, [("1010258", "200")]);
    let free_area: Vec<&str> = library["free_area_types"]
        .as_array()
        .unwrap()
        .iter()
        .map(|value| value.as_str().unwrap())
        .collect();
    assert_eq!(free_area, ["1", "-", "Lumberjack"]);

    // --out writes the same JSON report; existing files need --overwrite.
    let report_file = temp.path().join("scan-report.json");
    run_ok(&[
        "features",
        "icons-scan",
        "--app-dir",
        s(&app),
        "--folder",
        "_tFactoriesMods",
        "--out",
        s(&report_file),
    ]);
    let written: Value = serde_json::from_slice(&fs::read(&report_file).unwrap()).unwrap();
    assert_eq!(written["folders"][0]["scanned"], 2);
    let stderr = run_err(&[
        "features",
        "icons-scan",
        "--app-dir",
        s(&app),
        "--folder",
        "_tFactoriesMods",
        "--out",
        s(&report_file),
    ]);
    assert!(stderr.contains("refusing to overwrite"), "{stderr}");
    run_ok(&[
        "features",
        "icons-scan",
        "--app-dir",
        s(&app),
        "--folder",
        "_tFactoriesMods",
        "--out",
        s(&report_file),
        "--overwrite",
    ]);

    // Text output summary.
    let output = run_ok(&[
        "features",
        "icons-scan",
        "--app-dir",
        s(&app),
        "--folder",
        "_tFactoriesMods",
    ]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("icons-scan _tFactoriesMods"), "{stdout}");
    assert!(stdout.contains("library: 1 icon(s)"), "{stdout}");

    // Errors: no folder, no layout, traversal folder.
    let stderr = run_err(&["features", "icons-scan", "--app-dir", s(&app)]);
    assert!(stderr.contains("--folder"), "{stderr}");
    let stderr = run_err(&["features", "icons-scan", "--folder", "_tFactoriesMods"]);
    assert!(stderr.contains("--app-dir or --editor-files"), "{stderr}");
    let stderr = run_err(&[
        "features",
        "icons-scan",
        "--app-dir",
        s(&app),
        "--folder",
        "../evil",
    ]);
    assert!(
        stderr.contains("invalid icon/scan path component"),
        "{stderr}"
    );
}

fn wrapper_xml(template: &str, guid: &str) -> String {
    format!(
        "<ModOps><ModOp GUID=\"1\" Type=\"Replace\" Path=\"/\"><Asset><Template>{template}</Template><Values><Standard><GUID>{guid}</GUID></Standard></Values></Asset></ModOp></ModOps>"
    )
}

fn library_texts_file(temp: &tempfile::TempDir, pairs: &[(&str, &str)]) -> PathBuf {
    let mut xml = String::from("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<TextExport><Texts>\n");
    for (guid, text) in pairs {
        xml.push_str(&format!(
            "  <Text><GUID>{guid}</GUID><Text>{text}</Text></Text>\n"
        ));
    }
    xml.push_str("</Texts></TextExport>\n");
    let path = temp.path().join("texts_library.xml");
    write_file(&path, xml);
    path
}

#[test]
fn icons_library_generates_pngs_from_explicit_and_cache_icons() {
    let temp = tempdir().unwrap();
    let app = temp.path().join("app");
    let t_all = app.join("EditorFiles/_tAll");
    write_file(
        &t_all.join("5001 [Kartoffel].xml"),
        wrapper_xml("Product", "5001"),
    );
    write_file(
        &t_all.join("5002 [Bauer].xml"),
        wrapper_xml("FarmBuilding", "5002"),
    );
    let source_5001 = temp.path().join("sources/5001.png");
    let source_5002 = temp.path().join("sources/5002.png");
    write_file(&source_5001, b"PNG-5001");
    write_file(&source_5002, b"PNG-5002");
    let texts = library_texts_file(&temp, &[("5001", "Kartoffel"), ("5002", "Bauer")]);
    let out = temp.path().join("icons-out");

    let output = run_ok(&[
        "features",
        "icons-library",
        "--app-dir",
        s(&app),
        "--icon",
        &format!("5001={}", s(&source_5001)),
        "--icon",
        &format!("5002={}", s(&source_5002)),
        "--texts",
        s(&texts),
        "--out",
        s(&out),
        "--json",
    ]);
    let report = json_stdout(&output);
    assert_eq!(report["dry_run"], false);
    assert_eq!(report["copied_count"], 2);
    let copied = report["copied"].as_array().unwrap();
    let product = copied.iter().find(|row| row["guid"] == "5001").unwrap();
    assert_eq!(product["template"], "Product");
    assert_eq!(product["category"], "Products");
    assert_eq!(product["converted_dds"], false);
    let farm = copied.iter().find(|row| row["guid"] == "5002").unwrap();
    assert_eq!(farm["category"], "Farms");
    let product_path = out.join("Products/5001 [Kartoffel].png");
    let farm_path = out.join("Farms/5002 [Bauer].png");
    assert_eq!(fs::read(&product_path).unwrap(), b"PNG-5001");
    assert_eq!(fs::read(&farm_path).unwrap(), b"PNG-5002");

    // Existing non-empty output folder needs --overwrite.
    let stderr = run_err(&[
        "features",
        "icons-library",
        "--app-dir",
        s(&app),
        "--icon",
        &format!("5001={}", s(&source_5001)),
        "--texts",
        s(&texts),
        "--out",
        s(&out),
    ]);
    assert!(stderr.contains("not empty"), "{stderr}");
    run_ok(&[
        "features",
        "icons-library",
        "--app-dir",
        s(&app),
        "--icon",
        &format!("5001={}", s(&source_5001)),
        "--texts",
        s(&texts),
        "--out",
        s(&out),
        "--overwrite",
    ]);

    // Dry run plans icons without writing.
    let dry_out = temp.path().join("icons-dry");
    let output = run_ok(&[
        "features",
        "icons-library",
        "--app-dir",
        s(&app),
        "--icon",
        &format!("5001={}", s(&source_5001)),
        "--texts",
        s(&texts),
        "--out",
        s(&dry_out),
        "--dry-run",
        "--json",
    ]);
    let planned = json_stdout(&output);
    assert_eq!(planned["dry_run"], true);
    assert_eq!(planned["written"], false);
    assert_eq!(planned["icons_in_library"], 1);
    assert_eq!(planned["planned"][0]["guid"], "5001");
    assert_eq!(planned["planned"][0]["folder"], "Products");
    assert!(!dry_out.exists());

    // Library from Temp/icons.cache (`load_modtool_caches`) instead of --icon.
    let app_cache = temp.path().join("app-cache");
    write_file(
        &app_cache.join("EditorFiles/_tAll/5001 [Kartoffel].xml"),
        wrapper_xml("Product", "5001"),
    );
    write_file(
        &app_cache.join("Temp/icons.cache"),
        format!("5001->{}\n", s(&source_5001)),
    );
    let cache_out = temp.path().join("icons-cache-out");
    let output = run_ok(&[
        "features",
        "icons-library",
        "--app-dir",
        s(&app_cache),
        "--texts",
        s(&texts),
        "--out",
        s(&cache_out),
        "--json",
    ]);
    let report = json_stdout(&output);
    assert_eq!(report["copied_count"], 1);
    assert_eq!(report["copied"][0]["guid"], "5001");
    assert!(cache_out.join("Products/5001 [Kartoffel].png").is_file());

    // Error paths.
    let stderr = run_err(&[
        "features",
        "icons-library",
        "--app-dir",
        s(&app),
        "--icon",
        "noequals",
        "--texts",
        s(&texts),
        "--out",
        s(&temp.path().join("err1")),
    ]);
    assert!(stderr.contains("expected GUID=PATH"), "{stderr}");
    let stderr = run_err(&[
        "features",
        "icons-library",
        "--app-dir",
        s(&app),
        "--icon",
        &format!("5001={}", s(&temp.path().join("missing.png"))),
        "--texts",
        s(&texts),
        "--out",
        s(&temp.path().join("err2")),
    ]);
    assert!(stderr.contains("source file not found"), "{stderr}");
    let app_no_tall = temp.path().join("app-no-tall");
    fs::create_dir_all(app_no_tall.join("Temp")).unwrap();
    let stderr = run_err(&[
        "features",
        "icons-library",
        "--app-dir",
        s(&app_no_tall),
        "--texts",
        s(&texts),
        "--out",
        s(&temp.path().join("err3")),
    ]);
    assert!(
        stderr.contains("EditorFiles/_tAll folder not found"),
        "{stderr}"
    );
    let stderr = run_err(&[
        "features",
        "icons-library",
        "--app-dir",
        s(&app),
        "--texts",
        s(&temp.path().join("missing-texts.xml")),
        "--out",
        s(&temp.path().join("err4")),
    ]);
    assert!(stderr.contains("texts file not found"), "{stderr}");

    // Real shipped DDS fixture: DDS -> PNG conversion inside GENICONLIB.
    let Some(root) = fixture_root() else {
        return;
    };
    let shipped_dds =
        root.join("EditorFiles/ResearchFeature/data/modgraphics/icons/icon_chocolate_0.dds");
    if !shipped_dds.is_file() {
        return;
    }
    let dds_copy = temp.path().join("dds/icon_chocolate_0.dds");
    write_file(&dds_copy, fs::read(&shipped_dds).unwrap());
    let app_dds = temp.path().join("app-dds");
    write_file(
        &app_dds.join("EditorFiles/_tAll/6001 [Kakao].xml"),
        wrapper_xml("Product", "6001"),
    );
    let dds_texts = library_texts_file(&temp, &[("6001", "Kakao")]);
    let dds_out = temp.path().join("icons-dds-out");
    let output = run_ok(&[
        "features",
        "icons-library",
        "--app-dir",
        s(&app_dds),
        "--icon",
        &format!("6001={}", s(&dds_copy)),
        "--texts",
        s(&dds_texts),
        "--out",
        s(&dds_out),
        "--json",
    ]);
    let report = json_stdout(&output);
    assert_eq!(report["copied_count"], 1);
    assert_eq!(report["copied"][0]["converted_dds"], true);
    let png = fs::read(dds_out.join("Products/6001 [Kakao].png")).unwrap();
    assert_eq!(&png[..4], [0x89, b'P', b'N', b'G']);
}

#[test]
fn mods_list_reports_active_passive_source_and_find_guid() {
    let temp = tempdir().unwrap();
    let anno = temp.path().join("anno");
    let mods = anno.join("mods");
    write_file(
        &mods.join("_ProductMod/modtool.tag"),
        "[ModTool]\nProduct\n",
    );
    write_file(
        &mods.join("_ProductMod/data/config/export/main/asset/assets.xml"),
        "<ModOps><ModOp Type=\"replace\" GUID=\"1400000001\"><Asset><Template>Product</Template><Values><Standard><GUID>1400000001</GUID></Standard></Values></Asset></ModOp></ModOps>",
    );
    write_file(
        &mods.join("_ProductMod/modinfo.json"),
        r#"{"ModID":"my-mod","Version":"1.0.0","ModName":{"English":"My Mod"},"Category":{"English":"Gameplay"}}"#,
    );
    write_file(&mods.join("-PassiveMod/modtool.tag"), "[ModTool]\nItem\n");
    fs::create_dir_all(mods.join("AlienMod")).unwrap();
    write_file(&mods.join("TaggedEmpty/modtool.tag"), "[ModTool]\n\n");
    write_file(
        &mods.join("TaggedEmpty/data/config/export/main/asset/assets.xml"),
        "<ModOps><ModOp Type=\"replace\" GUID=\"1400000005\"><Asset><Template>FactoryBuilding7</Template><Values><Standard><GUID>1400000005</GUID></Standard></Values></Asset></ModOp></ModOps>",
    );
    write_file(&mods.join("0fert_Test/modtool.tag"), "[ModTool]\nProduct\n");

    let output = run_ok(&["features", "mods-list", "--anno-dir", s(&anno), "--json"]);
    let report = json_stdout(&output);
    assert_eq!(report["mode"], 0);
    assert_eq!(report["modtool_first"], true);
    assert_eq!(report["sorter"], "_");
    let active = report["lists"]["active"].as_array().unwrap();
    let names: Vec<&str> = active
        .iter()
        .map(|entry| entry["folder_name"].as_str().unwrap())
        .collect();
    assert!(names.contains(&"_ProductMod"), "{names:?}");
    assert!(names.contains(&"AlienMod"), "{names:?}");
    assert!(names.contains(&"TaggedEmpty"), "{names:?}");
    assert!(names.contains(&"0fert_Test"), "{names:?}");
    assert!(!names.contains(&"-PassiveMod"), "{names:?}");
    let passive = report["lists"]["passive"].as_array().unwrap();
    assert_eq!(passive.len(), 1);
    assert_eq!(passive[0]["folder_name"], "-PassiveMod");
    assert_eq!(passive[0]["origin"], "ModTool");
    assert_eq!(passive[0]["content_type"], "Item");
    assert_eq!(report["lists"]["source"], Value::Null);

    let entry = |folder: &str| -> &Value {
        active
            .iter()
            .find(|entry| entry["folder_name"] == folder)
            .unwrap_or_else(|| panic!("missing entry {folder}"))
    };
    let product = entry("_ProductMod");
    assert_eq!(product["origin"], "ModTool");
    assert_eq!(product["content_type"], "Product");
    assert_eq!(product["read_tag"], "Product");
    assert_eq!(product["has_assets_xml"], true);
    assert_eq!(product["list_icon"], "lv_mod.bmp");
    assert_eq!(product["tag"]["first_line"], "[ModTool]");
    assert_eq!(product["tag"]["content_type"], "Product");
    assert_eq!(product["tag"]["line_count"], 2);
    assert_eq!(product["modinfo"]["mod_id"], "my-mod");
    assert_eq!(product["modinfo"]["name"], "My Mod");
    assert_eq!(product["modinfo"]["category"], "Gameplay");

    let alien = entry("AlienMod");
    assert_eq!(alien["origin"], "Alien");
    assert_eq!(alien["content_type"], "");
    assert_eq!(alien["has_assets_xml"], false);
    assert_eq!(alien["list_icon"], "lv_mod_ALIEN.bmp");
    assert_eq!(alien["tag"], Value::Null);
    assert_eq!(alien["modinfo"], Value::Null);

    // Empty second tag line falls back to the assets.xml template.
    let tagged = entry("TaggedEmpty");
    assert_eq!(tagged["origin"], "ModTool");
    assert_eq!(tagged["content_type"], "FactoryBuilding7");

    // sorter("_") only overrides `_0fert_*`; plain `0fert_*` stays "Product".
    assert_eq!(entry("0fert_Test")["content_type"], "Product");
    let output = run_ok(&[
        "features",
        "mods-list",
        "--anno-dir",
        s(&anno),
        "--modtool-first",
        "false",
        "--json",
    ]);
    let report = json_stdout(&output);
    assert_eq!(report["modtool_first"], false);
    assert_eq!(report["sorter"], "");
    let active = report["lists"]["active"].as_array().unwrap();
    let fert = active
        .iter()
        .find(|entry| entry["folder_name"] == "0fert_Test")
        .unwrap();
    assert_eq!(fert["content_type"], "Fertility");

    // Text output.
    let output = run_ok(&["features", "mods-list", "--anno-dir", s(&anno)]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("active:"), "{stdout}");
    assert!(stdout.contains("passive: 1 mod folder(s)"), "{stdout}");
    assert!(stdout.contains("_ProductMod"), "{stdout}");

    // Modes 1, 2 and 3.
    let output = run_ok(&[
        "features",
        "mods-list",
        "--anno-dir",
        s(&anno),
        "--mode",
        "1",
        "--json",
    ]);
    assert_eq!(json_stdout(&output)["lists"]["passive"], Value::Null);
    let output = run_ok(&[
        "features",
        "mods-list",
        "--anno-dir",
        s(&anno),
        "--mode",
        "2",
        "--json",
    ]);
    assert_eq!(json_stdout(&output)["lists"]["active"], Value::Null);

    let source_root = temp.path().join("source-mods");
    write_file(
        &source_root.join("SrcMod/modtool.tag"),
        "[ModTool]\nProduct\n",
    );
    let output = run_ok(&[
        "features",
        "mods-list",
        "--mode",
        "3",
        "--root",
        s(&source_root),
        "--json",
    ]);
    let report = json_stdout(&output);
    assert_eq!(report["lists"]["active"], Value::Null);
    assert_eq!(report["lists"]["passive"], Value::Null);
    assert_eq!(report["lists"]["source"][0]["folder_name"], "SrcMod");
    assert_eq!(report["lists"]["source"][0]["content_type"], "Product");

    // MODFIND: search <anno>/mods or an explicit --root.
    let output = run_ok(&[
        "features",
        "mods-list",
        "--anno-dir",
        s(&anno),
        "--find-guid",
        "1400000001",
        "--json",
    ]);
    let found = json_stdout(&output);
    assert_eq!(found["query"], "1400000001");
    assert_eq!(found["count"], 1);
    assert_eq!(found["matches"][0], "_ProductMod");
    let output = run_ok(&[
        "features",
        "mods-list",
        "--root",
        s(&mods),
        "--find-guid",
        "1400000005",
    ]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("mod-find: 1 match(es)"), "{stdout}");
    assert!(stdout.contains("TaggedEmpty"), "{stdout}");

    // Errors.
    let stderr = run_err(&["features", "mods-list"]);
    assert!(stderr.contains("--anno-dir"), "{stderr}");
    let stderr = run_err(&["features", "mods-list", "--mode", "3"]);
    assert!(stderr.contains("--mode 3 requires --root"), "{stderr}");
    let stderr = run_err(&["features", "mods-list", "--find-guid", "1"]);
    assert!(
        stderr.contains("--find-guid requires --root or --anno-dir"),
        "{stderr}"
    );
    let stderr = run_err(&[
        "features",
        "mods-list",
        "--anno-dir",
        s(&temp.path().join("missing-anno")),
    ]);
    assert!(stderr.contains("not a directory"), "{stderr}");
}

#[test]
fn settings_show_reports_ini_and_defaults_read_only() {
    let temp = tempdir().unwrap();
    let app = temp.path().join("app");
    // Windows-1252 byte 0xE4 ("Jäger") exercises legacy encoding detection.
    let mut ini = Vec::new();
    ini.extend_from_slice(
        b"lang_gui=0\r\nlang=german\r\ngamepath=C:\\Games\\Anno 1800\r\nbase_guid=1400000123\r\nmodtool_first=1\r\nuser_name=J",
    );
    ini.push(0xE4);
    ini.extend_from_slice(b"ger\r\nunknown_key=abc\r\n<users>\r\nJ");
    ini.push(0xE4);
    ini.extend_from_slice(b"ger=1400000123\r\n</users>\r\n");
    write_file(&app.join("AssetEditor.ini"), &ini);
    let output = run_ok(&["features", "settings-show", "--app-dir", s(&app), "--json"]);
    let report = json_stdout(&output);
    assert_eq!(report["existed"], true);
    assert_eq!(report["needs_setup"], false);
    assert_eq!(report["encoding"], "Windows-1252");
    assert_eq!(report["settings"]["language"]["name"], "English");
    assert_eq!(report["settings"]["language"]["index"], 0);
    assert_eq!(report["settings"]["game_language"], "german");
    assert_eq!(
        report["settings"]["game_path"], "C:\\Games\\Anno 1800",
        "{report}"
    );
    assert_eq!(report["settings"]["base_guid"], 1400000123u64);
    assert_eq!(report["settings"]["user_name"], "Jäger");
    assert_eq!(report["settings"]["modtool_first"], true);
    assert_eq!(report["settings"]["sorter"], "_");
    assert_eq!(report["unknown_keys"], 1);
    assert_eq!(report["users_loaded"], 1);
    assert!(
        report["settings"]["users"]
            .as_array()
            .unwrap()
            .iter()
            .any(|user| user["name"] == "Jäger" && user["base_guid"] == 1400000123u64),
        "{report}"
    );
    assert!(
        report["settings"]["extra_lines"]
            .as_array()
            .unwrap()
            .iter()
            .any(|line| line == "unknown_key=abc")
    );
    assert!(
        report["config_path"]
            .as_str()
            .unwrap()
            .ends_with("AssetEditor.ini")
    );
    assert!(
        report["paths"]["source_xml_dir"]
            .as_str()
            .unwrap()
            .ends_with("source_xml")
    );
    assert_eq!(report["effective_game_language"], "english");
    assert_eq!(report["game_texts_missing"], true);

    // Text output.
    let output = run_ok(&["features", "settings-show", "--app-dir", s(&app)]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("settings:"), "{stdout}");
    assert!(stdout.contains("AssetEditor.ini"), "{stdout}");
    assert!(stdout.contains("English"), "{stdout}");

    // Missing INI: effective defaults, read-only (nothing created).
    let empty_app = temp.path().join("empty-app");
    fs::create_dir_all(&empty_app).unwrap();
    let output = run_ok(&[
        "features",
        "settings-show",
        "--app-dir",
        s(&empty_app),
        "--json",
    ]);
    let report = json_stdout(&output);
    assert_eq!(report["existed"], false);
    assert_eq!(report["needs_setup"], true);
    assert_eq!(report["bytes"], 0);
    assert_eq!(report["settings"]["base_guid"], 1400000000u64);
    assert_eq!(report["settings"]["language"]["name"], "German");
    assert_eq!(report["settings"]["modtool_first"], true);
    assert!(!empty_app.join("AssetEditor.ini").exists());
    assert_eq!(fs::read_dir(&empty_app).unwrap().count(), 0);

    // Malformed values fall back to defaults with warnings.
    let bad_app = temp.path().join("bad-app");
    write_file(
        &bad_app.join("AssetEditor.ini"),
        "base_guid=notanumber\r\nlang_gui=99\r\n",
    );
    let output = run_ok(&[
        "features",
        "settings-show",
        "--app-dir",
        s(&bad_app),
        "--json",
    ]);
    let report = json_stdout(&output);
    assert_eq!(report["existed"], true);
    assert_eq!(report["settings"]["base_guid"], 1400000000u64);
    assert!(
        !report["warnings"].as_array().unwrap().is_empty(),
        "{report}"
    );
}

#[test]
fn features_help_and_doctor_advertise_the_new_commands() {
    let output = run_ok(&["features", "--help"]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    for command in [
        "split-assets",
        "export-templates",
        "icons-scan",
        "icons-library",
        "mods-list",
        "settings-show",
        "history-parse",
        "assets-origin",
        "buildmenu-using",
        "buildmenu-prodchain",
        "translation-create",
        "translation-rows",
        "guid-scan",
        "triggers-render",
        "guid-check",
        "costs",
        "guid-release-preview",
        "translation-reset",
        "translation-refresh",
        "regions-show",
        "pop-max-res",
        "mods-anno",
    ] {
        assert!(
            stdout.contains(command),
            "missing {command} in help: {stdout}"
        );
    }
    assert!(
        stdout.contains("tools from the CLI:")
            && stdout.contains("export/icon helpers")
            && stdout.contains("history/buildmenu/translation/GUID/trigger/cost inspection")
            && stdout.contains("settings/mod listing"),
        "stale features about text: {stdout}"
    );
    let output = run_ok(&["doctor", "--json"]);
    let report = json_stdout(&output);
    for flag in [
        "split_assets",
        "export_templates",
        "icons_scan",
        "icons_library",
        "mods_list",
        "settings_show",
        "history_parse",
        "assets_origin",
        "buildmenu_using",
        "buildmenu_prodchain",
        "translation_create",
        "translation_rows",
        "guid_scan",
        "triggers_render",
        "guid_check",
        "costs",
        "guid_release_preview",
        "translation_reset",
    ] {
        assert_eq!(
            report["capabilities"]["features_cli"][flag], true,
            "missing doctor flag {flag}: {report}"
        );
    }
    let output = run_ok(&["doctor"]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Features CLI:"), "{stdout}");
    assert!(stdout.contains("split-assets"), "{stdout}");
    assert!(stdout.contains("triggers-render"), "{stdout}");
    assert!(stdout.contains("guid-check"), "{stdout}");
    assert!(stdout.contains("costs"), "{stdout}");
    assert!(stdout.contains("guid-release-preview"), "{stdout}");
    assert!(stdout.contains("translation-reset"), "{stdout}");
}

#[test]
fn history_parse_and_assets_origin_report_workspace_and_origin() {
    let temp = tempdir().unwrap();
    let ws = temp.path().join("plan.wsp");
    write_file(
        &ws,
        "[history]\r\n15000000\r\nnot-a-guid\r\n15000000\r\n1010052\r\n[other]\r\n1400000001\r\n",
    );
    let output = run_ok(&["features", "history-parse", s(&ws), "--json"]);
    let report = json_stdout(&output);
    assert_eq!(report["file"].as_str().unwrap(), s(&ws));
    assert_eq!(report["capacity"], 640);
    assert_eq!(report["history_max"], 640);
    assert_eq!(report["section_found"], true);
    assert_eq!(report["count"], 2);
    assert_eq!(
        report["entries"],
        serde_json::json!(["15000000", "1010052"])
    );
    assert_eq!(report["skipped_invalid"], 1);
    assert_eq!(report["skipped_duplicate"], 1);
    assert_eq!(report["truncated"], 0);

    // Capacity truncation.
    let big = temp.path().join("big.wsp");
    let mut text = String::from("[history]\r\n");
    for index in 1..=5 {
        text.push_str(&format!("{index}\r\n"));
    }
    write_file(&big, text);
    let output = run_ok(&[
        "features",
        "history-parse",
        s(&big),
        "--capacity",
        "2",
        "--json",
    ]);
    let report = json_stdout(&output);
    assert_eq!(report["capacity"], 2);
    assert_eq!(report["entries"], serde_json::json!(["1", "2"]));
    assert_eq!(report["truncated"], 3);

    // Missing [history] section is reported, not an error.
    let no_section = temp.path().join("nosection.wsp");
    write_file(&no_section, "[other]\r\n1\r\n");
    let output = run_ok(&["features", "history-parse", s(&no_section), "--json"]);
    let report = json_stdout(&output);
    assert_eq!(report["section_found"], false);
    assert_eq!(report["count"], 0);

    // Text output.
    let output = run_ok(&["features", "history-parse", s(&ws)]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("history-parse: 2 entries"), "{stdout}");
    assert!(stdout.contains("entries: 15000000 1010052"), "{stdout}");

    // Errors.
    let stderr = run_err(&[
        "features",
        "history-parse",
        s(&temp.path().join("missing.wsp")),
    ]);
    assert!(stderr.contains("workspace file not found"), "{stderr}");
    let stderr = run_err(&["features", "history-parse", s(&ws), "--capacity", "0"]);
    assert!(stderr.contains("--capacity"), "{stderr}");

    // ASSETTYPE / asset_origin classification.
    let origin = |args: &[&str]| -> Value {
        let mut full = vec!["features", "assets-origin"];
        full.extend_from_slice(args);
        json_stdout(&run_ok(&full))
    };
    let plain = origin(&["--guid", "15000000", "--json"]);
    assert_eq!(plain["guid"], "15000000");
    assert_eq!(plain["origin"], "original");
    assert_eq!(plain["asset_type"], 0);
    assert_eq!(plain["legend_label"], "Original object");
    assert_eq!(plain["is_mod_file"], false);
    assert_eq!(plain["guid_range_low"], 1_400_000_000u64);
    let edited = origin(&["--guid", "15000000", "--mod-file", "--json"]);
    assert_eq!(edited["origin"], "edited");
    assert_eq!(edited["asset_type"], 1);
    assert_eq!(edited["legend_label"], "Edited object");
    let created = origin(&["--guid", "1400000001", "--json"]);
    assert_eq!(created["origin"], "created");
    assert_eq!(created["asset_type"], 2);
    assert_eq!(created["legend_label"], "Created object");
    let created_mod = origin(&["--guid", "1400000001", "--mod-file", "--json"]);
    assert_eq!(created_mod["origin"], "created");
    let output = run_ok(&[
        "features",
        "assets-origin",
        "--guid",
        "15000000",
        "--mod-file",
    ]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Edited object"), "{stdout}");
}

#[test]
fn buildmenu_using_and_prodchain_inspect_wrappers() {
    let temp = tempdir().unwrap();
    let app = temp.path().join("app");
    let editor_files = app.join("EditorFiles");
    write_file(
        &editor_files.join("_lMenuAll/xml.list"),
        "9001 [TestMenu].xml\n9002 [OtherMenu].xml\n",
    );
    // Menu 9001 lists chain 112709 and building 2000000201 directly.
    write_file(
        &editor_files.join("_lGlobalBuildMenu/all/9001 [TestMenu].xml"),
        r#"<ModOps><ModOp Type="replace" GUID="9001"><Asset><Template>ConstructionCategory</Template><Values><Standard><GUID>9001</GUID></Standard><ConstructionCategory><BuildingList><Item><Building>112709</Building></Item><Item><Building>2000000201</Building></Item></BuildingList></ConstructionCategory></Values></Asset></ModOp></ModOps>"#,
    );
    // Menu 9002 is unrelated.
    write_file(
        &editor_files.join("_lGlobalBuildMenu/all/9002 [OtherMenu].xml"),
        r#"<ModOps><ModOp Type="replace" GUID="9002"><Asset><Template>ConstructionCategory</Template><Values><Standard><GUID>9002</GUID></Standard><ConstructionCategory><BuildingList><Item><Building>2000000301</Building></Item></BuildingList></ConstructionCategory></Values></Asset></ModOp></ModOps>"#,
    );
    // Binary chain 112709 with output building 2000000001.
    write_file(
        &editor_files.join("ProductionChain/112709 [Bretter].xml"),
        r#"<ModOps><ModOp Type="replace" GUID="112709"><Asset><Template>ProductionChain</Template><Values><Standard><GUID>112709</GUID></Standard><ProductionChain><Building>2000000001</Building><Tier1><Item><Building>2000000011</Building><Tier2><Item><Building>2000000021</Building><Tier3><Item><Building>2000000031</Building></Item></Tier3></Item><Item><Building>2000000022</Building></Item></Tier2></Item><Item><Building>2000000012</Building></Item></Tier1></ProductionChain></Values></Asset></ModOp></ModOps>"#,
    );
    // Ternary chain 112710 (3 Tier1 items).
    write_file(
        &editor_files.join("ProductionChain/112710 [Pemmikan].xml"),
        r#"<ModOps><ModOp Type="replace" GUID="112710"><Asset><Template>ProductionChain</Template><Values><Standard><GUID>112710</GUID></Standard><ProductionChain><Building>2000000101</Building><Tier1><Item><Building>2000000111</Building></Item><Item><Building>2000000112</Building></Item><Item><Building>2000000113</Building></Item></Tier1></ProductionChain></Values></Asset></ModOp></ModOps>"#,
    );

    // GETPRODCHAIN finds chain 112709 as the output chain of building 2000000001,
    // and MENUSUSING then matches menu 9001 (its BuildingList lists the chain).
    let output = run_ok(&[
        "features",
        "buildmenu-using",
        "2000000001",
        "--app-dir",
        s(&app),
        "--json",
    ]);
    let report = json_stdout(&output);
    assert_eq!(report["guid"], "2000000001");
    assert_eq!(report["menu_list_exists"], true);
    assert_eq!(report["chains"], serde_json::json!(["112709"]));
    assert_eq!(report["menus"], serde_json::json!(["9001"]));

    // A chain GUID listed directly in a menu also matches.
    let output = run_ok(&[
        "features",
        "buildmenu-using",
        "112709",
        "--app-dir",
        s(&app),
        "--json",
    ]);
    let report = json_stdout(&output);
    assert_eq!(report["menus"], serde_json::json!(["9001"]));

    // Unused GUID: no menus or chains.
    let output = run_ok(&[
        "features",
        "buildmenu-using",
        "2000000301",
        "--app-dir",
        s(&app),
        "--json",
    ]);
    let report = json_stdout(&output);
    assert_eq!(report["menus"], serde_json::json!(["9002"]));
    assert_eq!(report["chains"], serde_json::json!([]));
    let output = run_ok(&[
        "features",
        "buildmenu-using",
        "999999999",
        "--app-dir",
        s(&app),
    ]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("0 menu(s), 0 production chain(s)"),
        "{stdout}"
    );

    // NEWPRODCHAIN_LOAD + GETPRODCHAINMODE: binary chain.
    let output = run_ok(&[
        "features",
        "buildmenu-prodchain",
        "112709",
        "--app-dir",
        s(&app),
        "--json",
    ]);
    let report = json_stdout(&output);
    assert_eq!(report["guid"], "112709");
    assert_eq!(report["loaded_guid"], "112709");
    assert_eq!(report["mode"], "binary");
    assert_eq!(report["detected_mode"], "binary");
    assert_eq!(report["tier0"], "2000000001");
    assert_eq!(
        report["tier1"],
        serde_json::json!(["2000000011", "2000000012"])
    );
    assert_eq!(
        report["tier2"],
        serde_json::json!(["2000000021", "2000000022", "", ""])
    );
    let tier3 = report["tier3"].as_array().unwrap();
    assert_eq!(tier3.len(), 8);
    assert_eq!(tier3[0], "2000000031");
    assert!(tier3[1..].iter().all(|value| value == ""));

    // Ternary chain: 3 tier-1 slots, 6 tier-2 slots, no tier-3.
    let output = run_ok(&[
        "features",
        "buildmenu-prodchain",
        "112710",
        "--app-dir",
        s(&app),
        "--json",
    ]);
    let report = json_stdout(&output);
    assert_eq!(report["mode"], "ternary");
    assert_eq!(report["detected_mode"], "ternary");
    assert_eq!(
        report["tier1"],
        serde_json::json!(["2000000111", "2000000112", "2000000113"])
    );
    assert_eq!(report["tier2"].as_array().unwrap().len(), 6);
    assert!(report["tier3"].as_array().unwrap().is_empty());

    // Text mode.
    let output = run_ok(&[
        "features",
        "buildmenu-prodchain",
        "112709",
        "--app-dir",
        s(&app),
    ]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("buildmenu-prodchain: 112709 — binary mode"),
        "{stdout}"
    );
    assert!(stdout.contains("tier1 (2 slot(s), 2 filled)"), "{stdout}");

    // Unknown chain wrapper: loaded_guid null, no error.
    let output = run_ok(&[
        "features",
        "buildmenu-prodchain",
        "999",
        "--app-dir",
        s(&app),
        "--json",
    ]);
    let report = json_stdout(&output);
    assert_eq!(report["loaded_guid"], Value::Null);
    assert_eq!(report["tier1"], serde_json::json!(["", ""]));
    let output = run_ok(&[
        "features",
        "buildmenu-prodchain",
        "999",
        "--app-dir",
        s(&app),
    ]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("no wrapper found"), "{stdout}");

    // Errors.
    let stderr = run_err(&[
        "features",
        "buildmenu-using",
        "112709",
        "--app-dir",
        s(&temp.path().join("missing-app")),
    ]);
    assert!(stderr.contains("app folder not found"), "{stderr}");
    let empty_app = temp.path().join("empty-app");
    fs::create_dir_all(&empty_app).unwrap();
    let stderr = run_err(&[
        "features",
        "buildmenu-prodchain",
        "112709",
        "--app-dir",
        s(&empty_app),
    ]);
    assert!(stderr.contains("EditorFiles folder not found"), "{stderr}");
}

#[test]
fn translation_create_and_rows_roundtrip() {
    let temp = tempdir().unwrap();
    let app = temp.path().join("app");
    let seed_path = app.join("res/trans_ger.xml");
    write_file(
        &seed_path,
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<Translations>\n\t<Item>\n\t\t<gui>File</gui>\n\t\t<trans>Datei</trans>\n\t</Item>\n\t<Item>\n\t\t<gui>Close</gui>\n\t\t<trans>Schließen</trans>\n\t</Item>\n</Translations>\n",
    );
    let out = temp.path().join("out/trans_eng.xml");

    let output = run_ok(&[
        "features",
        "translation-create",
        "--app-dir",
        s(&app),
        "--out",
        s(&out),
        "--json",
    ]);
    let report = json_stdout(&output);
    assert_eq!(report["created"], true);
    assert_eq!(report["added"], 2);
    assert_eq!(report["already_present"], 0);
    assert_eq!(report["seed_gui_entries"], 2);
    let text = fs::read_to_string(&out).unwrap();
    assert!(text.contains("<gui>File</gui>"), "{text}");
    assert!(text.contains("<gui>Close</gui>"), "{text}");
    assert!(text.contains("<trans>File</trans>"), "{text}");
    assert!(app.join("res/trans_ger.xml").is_file(), "seed untouched");

    // Rows of the freshly generated file: untranslated GUIs map to themselves.
    let output = run_ok(&["features", "translation-rows", s(&out), "--json"]);
    let rows = json_stdout(&output);
    assert_eq!(rows["count"], 2);
    assert_eq!(rows["rows"][0]["gui"], "File");
    assert_eq!(rows["rows"][0]["trans"], "File");
    assert_eq!(rows["rows"][1]["gui"], "Close");
    assert_eq!(rows["rows"][1]["trans"], "Close");

    // Text output.
    let output = run_ok(&["features", "translation-rows", s(&out)]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("translation-rows: 2 row(s)"), "{stdout}");
    assert!(stdout.contains("File\tFile"), "{stdout}");
    let output = run_ok(&[
        "features",
        "translation-create",
        "--app-dir",
        s(&app),
        "--out",
        s(&temp.path().join("out/trans_fra.xml")),
    ]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("translation-create: created"), "{stdout}");

    // Existing target requires --overwrite; completing it adds nothing.
    let stderr = run_err(&[
        "features",
        "translation-create",
        "--app-dir",
        s(&app),
        "--out",
        s(&out),
    ]);
    assert!(stderr.contains("output file already exists"), "{stderr}");
    let output = run_ok(&[
        "features",
        "translation-create",
        "--app-dir",
        s(&app),
        "--out",
        s(&out),
        "--overwrite",
        "--json",
    ]);
    let report = json_stdout(&output);
    assert_eq!(report["created"], false);
    assert_eq!(report["added"], 0);
    assert_eq!(report["already_present"], 2);

    // Partial existing target: only the missing GUI is appended and the
    // existing translation is preserved.
    let partial = temp.path().join("partial.xml");
    write_file(
        &partial,
        "<?xml version=\"1.0\"?>\n<Translations>\n\t<Item>\n\t\t<gui>File</gui>\n\t\t<trans>Fichier</trans>\n\t</Item>\n</Translations>\n",
    );
    let output = run_ok(&[
        "features",
        "translation-create",
        "--seed",
        s(&seed_path),
        "--out",
        s(&partial),
        "--overwrite",
        "--json",
    ]);
    let report = json_stdout(&output);
    assert_eq!(report["created"], false);
    assert_eq!(report["added"], 1);
    assert_eq!(report["already_present"], 1);
    let rows = json_stdout(&run_ok(&[
        "features",
        "translation-rows",
        s(&partial),
        "--json",
    ]));
    assert_eq!(rows["rows"][0]["gui"], "File");
    assert_eq!(rows["rows"][0]["trans"], "Fichier");
    assert_eq!(rows["rows"][1]["gui"], "Close");
    assert_eq!(rows["rows"][1]["trans"], "Close");

    // Output guards: never write into the seed/app tree.
    let stderr = run_err(&[
        "features",
        "translation-create",
        "--app-dir",
        s(&app),
        "--out",
        s(&seed_path),
        "--overwrite",
    ]);
    assert!(
        stderr.contains("refusing to write into the input tree"),
        "{stderr}"
    );
    let stderr = run_err(&[
        "features",
        "translation-create",
        "--app-dir",
        s(&app),
        "--out",
        s(&app.join("trans_new.xml")),
    ]);
    assert!(
        stderr.contains("refusing to write into the input app tree"),
        "{stderr}"
    );
    assert!(!app.join("trans_new.xml").exists());

    // Error paths.
    let stderr = run_err(&[
        "features",
        "translation-create",
        "--out",
        s(&temp.path().join("out/x.xml")),
    ]);
    assert!(stderr.contains("--seed"), "{stderr}");
    let stderr = run_err(&[
        "features",
        "translation-create",
        "--seed",
        s(&temp.path().join("missing.xml")),
        "--out",
        s(&temp.path().join("out/y.xml")),
    ]);
    assert!(
        stderr.contains("seed translation file not found"),
        "{stderr}"
    );
    let empty_seed = temp.path().join("empty_seed.xml");
    write_file(&empty_seed, "<Translations></Translations>");
    let stderr = run_err(&[
        "features",
        "translation-create",
        "--seed",
        s(&empty_seed),
        "--out",
        s(&temp.path().join("out/z.xml")),
    ]);
    assert!(
        stderr.contains("cannot create translation file"),
        "{stderr}"
    );
    let stderr = run_err(&[
        "features",
        "translation-rows",
        s(&temp.path().join("missing.xml")),
    ]);
    assert!(stderr.contains("translation file not found"), "{stderr}");
    let bad = temp.path().join("bad.xml");
    write_file(&bad, "<!DOCTYPE Translations><Translations></Translations>");
    let stderr = run_err(&["features", "translation-rows", s(&bad)]);
    assert!(stderr.contains("cannot load GUI translations"), "{stderr}");
}

#[test]
fn guid_scan_reports_duplicates_and_separator_folders() {
    let temp = tempdir().unwrap();
    let mods = temp.path().join("mods");
    let assets = |name: &str| {
        mods.join(name)
            .join("data/config/export/main/asset/assets.xml")
    };
    let asset_xml = |guids: &[(&str, &str)]| -> String {
        let mut xml = String::from("<ModOps>");
        for (guid, info) in guids {
            xml.push_str(&format!(
                "<ModOp Type=\"replace\" GUID=\"{guid}\"><Asset><Template>Product</Template><Values><Standard><GUID>{guid}</GUID><InfoDescription>{info}</InfoDescription></Standard></Values></Asset></ModOp>"
            ));
        }
        xml.push_str("</ModOps>");
        xml
    };
    write_file(&assets("ModA"), asset_xml(&[("1500000001", "1500000002")]));
    write_file(&assets("ModB"), asset_xml(&[("1500000001", "1500000003")]));
    write_file(&assets("ModC"), asset_xml(&[("1500000002", "1500000004")]));
    // Same-mod duplicate: two assets share GUID 1500000009.
    write_file(
        &assets("ModD"),
        asset_xml(&[("1500000009", "1500000010"), ("1500000009", "1500000011")]),
    );
    // Separator folder skipped by ISSEPMOD.
    write_file(
        &assets("_yard_Test"),
        asset_xml(&[("1500000001", "1500000002")]),
    );
    // Folder without assets.xml is ignored.
    fs::create_dir_all(mods.join("NoAssets")).unwrap();
    // DTD is refused by the parser -> warning.
    write_file(&assets("BadMod"), "<!DOCTYPE ModOps><ModOps></ModOps>");

    let output = run_ok(&["features", "guid-scan", s(&mods), "--json"]);
    let report = json_stdout(&output);
    assert_eq!(report["root"].as_str().unwrap(), s(&mods));
    assert_eq!(report["mods_scanned"], 4);
    assert_eq!(report["skipped_sep_mods"][0], "_yard_Test (Ship yard)");
    assert!(
        !report["warnings"].as_array().unwrap().is_empty(),
        "{report}"
    );
    assert_eq!(report["duplicate_count"], 3, "{report}");
    let duplicates = report["duplicate_guids"].as_array().unwrap();
    let find = |guid: u64, mod_name: &str| -> &Value {
        duplicates
            .iter()
            .find(|entry| entry["guid"] == guid && entry["mod_name"] == mod_name)
            .unwrap_or_else(|| panic!("missing duplicate {guid} in {mod_name}: {duplicates:?}"))
    };
    let cross = find(1_500_000_001, "ModB");
    assert_eq!(cross["first_mod"], "ModA");
    assert_eq!(cross["field"], "GUID");
    assert_eq!(cross["first_field"], "GUID");
    assert_eq!(cross["same_mod"], false);
    let info_cross = find(1_500_000_002, "ModC");
    assert_eq!(info_cross["first_mod"], "ModA");
    assert_eq!(info_cross["field"], "GUID");
    assert_eq!(info_cross["first_field"], "InfoDescription");
    assert_eq!(info_cross["same_mod"], false);
    let same = find(1_500_000_009, "ModD");
    assert_eq!(same["first_mod"], "ModD");
    assert_eq!(same["same_mod"], true);

    // Text output.
    let output = run_ok(&["features", "guid-scan", s(&mods)]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("guid-scan: 4 mod(s) scanned"), "{stdout}");
    assert!(stdout.contains("3 duplicate(s)"), "{stdout}");
    assert!(stdout.contains("_yard_Test (Ship yard)"), "{stdout}");

    // Empty folder: no mods, no duplicates.
    let empty = temp.path().join("empty-mods");
    fs::create_dir_all(&empty).unwrap();
    let report = json_stdout(&run_ok(&["features", "guid-scan", s(&empty), "--json"]));
    assert_eq!(report["mods_scanned"], 0);
    assert_eq!(report["duplicate_count"], 0);

    let stderr = run_err(&["features", "guid-scan", s(&temp.path().join("missing"))]);
    assert!(
        stderr.contains("mods folder is not a directory"),
        "{stderr}"
    );
}

#[test]
fn triggers_render_previews_all_modes_and_writes_out() {
    let render = |args: &[&str]| -> Value {
        let mut full = vec!["features", "triggers-render"];
        full.extend_from_slice(args);
        json_stdout(&run_ok(&full))
    };

    // Default always-true: one trigger allocated from base 1400000000.
    let report = render(&["--asset", "1400000005", "--json"]);
    assert_eq!(report["asset_guid"], 1400000005u64);
    assert_eq!(report["mode"], "always-true");
    assert_eq!(report["trigger_guids"], serde_json::json!([1400000000u64]));
    assert_eq!(report["reset_guid"], Value::Null);
    assert_eq!(report["triggers"][0]["role"], "unlock");
    assert_eq!(report["triggers"][0]["kind"], "always_true");
    assert_eq!(report["triggers"][0]["fallback"], false);
    let xml = report["xml"].as_str().unwrap();
    assert!(xml.contains("<ModOp Type=\"addnextSibling\" GUID='130248'>"));
    assert!(xml.contains("<Template>ConditionAlwaysTrue</Template>"));
    assert!(xml.contains("<Asset>1400000005</Asset>"), "{xml}");

    // Objects mode: unhide + unlock triggers, deterministic GUIDs and amounts.
    let report = render(&[
        "--asset",
        "1400000005",
        "--mode",
        "objects",
        "--unhide-guid",
        "1010017",
        "--unlock-guid",
        "1010196",
        "--unhide-amount",
        "2",
        "--unlock-amount",
        "3",
        "--base-guid",
        "1400000500",
        "--json",
    ]);
    assert_eq!(report["mode"], "objects");
    assert_eq!(
        report["trigger_guids"],
        serde_json::json!([1400000500u64, 1400000501u64])
    );
    assert_eq!(report["triggers"][0]["role"], "unhide");
    assert_eq!(report["triggers"][1]["role"], "unlock");
    assert_eq!(report["triggers"][0]["kind"], "event");
    assert_eq!(report["triggers"][1]["kind"], "event");
    assert_eq!(report["triggers"][0]["fallback"], false);
    assert_eq!(report["triggers"][0]["target"]["guid"], 1010017u64);
    assert_eq!(report["triggers"][0]["target"]["amount"], 2);
    assert_eq!(report["triggers"][1]["target"]["resolved_amount"], 3);
    let xml = report["xml"].as_str().unwrap();
    assert!(xml.contains("<ConditionEvent>"), "{xml}");
    assert!(
        xml.contains("<ContextAsset>1010017</ContextAsset>"),
        "{xml}"
    );
    assert!(xml.contains("<EventCount>2</EventCount>"), "{xml}");

    // Missing unlock target falls back to the always-true trigger.
    let report = render(&[
        "--asset",
        "1400000005",
        "--mode",
        "objects",
        "--unhide-guid",
        "1010017",
        "--json",
    ]);
    assert_eq!(report["triggers"][0]["kind"], "event");
    assert_eq!(report["triggers"][1]["kind"], "always_true");
    assert_eq!(report["triggers"][1]["fallback"], true);

    // Unlock mode: ConditionUnlocked for both halves.
    let report = render(&[
        "--asset",
        "1400000005",
        "--mode",
        "unlock",
        "--unhide-guid",
        "1010017",
        "--unlock-guid",
        "1010196",
        "--json",
    ]);
    assert_eq!(report["triggers"][0]["kind"], "unlocked");
    assert_eq!(report["triggers"][1]["kind"], "unlocked");
    let xml = report["xml"].as_str().unwrap();
    assert!(xml.contains("<ConditionUnlocked>"), "{xml}");
    assert!(
        xml.contains("<UnlockNeeded>1010196</UnlockNeeded>"),
        "{xml}"
    );

    // Population mode: ConditionPlayerCounter with amounts.
    let report = render(&[
        "--asset",
        "1400000005",
        "--mode",
        "population",
        "--unhide-guid",
        "1010017",
        "--unlock-guid",
        "1010196",
        "--unhide-amount",
        "500",
        "--unlock-amount",
        "1000",
        "--json",
    ]);
    assert_eq!(report["triggers"][0]["kind"], "population");
    assert_eq!(report["triggers"][1]["kind"], "population");
    let xml = report["xml"].as_str().unwrap();
    assert!(xml.contains("<ConditionPlayerCounter>"), "{xml}");
    assert!(xml.contains("<CounterAmount>500</CounterAmount>"), "{xml}");
    assert!(xml.contains("<CounterAmount>1000</CounterAmount>"), "{xml}");

    // Anchor, passive/chain items and TEXTFORID name comments.
    let report = render(&[
        "--asset",
        "1400000005",
        "--anchor",
        "112790",
        "--passive-guid",
        "1010017",
        "--chain-guid",
        "1010196",
        "--name",
        "1400000005=Test Asset",
        "--json",
    ]);
    let xml = report["xml"].as_str().unwrap();
    assert_eq!(report["anchor_guid"], 112790u64);
    assert!(xml.contains("GUID='112790'"), "{xml}");
    assert!(xml.contains("<!-- Test Asset -->"), "{xml}");
    assert!(xml.contains("<!-- Production Chain -->"), "{xml}");
    assert!(xml.contains("<Asset>1010017</Asset>"), "{xml}");
    assert!(xml.contains("<Asset>1010196</Asset>"), "{xml}");

    // Reset trigger appends an ActionRegisterTrigger ModOp and allocates a GUID.
    let report = render(&["--asset", "1400000005", "--reset-trigger", "--json"]);
    assert_eq!(report["trigger_guids"], serde_json::json!([1400000000u64]));
    assert_eq!(report["reset_guid"], 1400000001u64);
    let xml = report["xml"].as_str().unwrap();
    assert!(xml.contains("ActionRegisterTrigger"), "{xml}");
    assert!(
        xml.contains("<TriggerAsset>1400000000</TriggerAsset>"),
        "{xml}"
    );

    // --out writes the generated XML; existing files need --overwrite.
    let temp = tempdir().unwrap();
    let out = temp.path().join("trigger.xml");
    let report = render(&[
        "--asset",
        "1400000005",
        "--mode",
        "unlock",
        "--unhide-guid",
        "1010017",
        "--unlock-guid",
        "1010196",
        "--out",
        s(&out),
        "--json",
    ]);
    assert_eq!(report["written"].as_str().unwrap(), s(&out));
    let written = fs::read_to_string(&out).unwrap();
    assert!(written.starts_with("<ModOps>\n"), "{written}");
    assert!(written.contains("<ConditionUnlocked>"), "{written}");
    let stderr = run_err(&[
        "features",
        "triggers-render",
        "--asset",
        "1400000005",
        "--out",
        s(&out),
    ]);
    assert!(stderr.contains("refusing to overwrite"), "{stderr}");
    run_ok(&[
        "features",
        "triggers-render",
        "--asset",
        "1400000005",
        "--out",
        s(&out),
        "--overwrite",
    ]);

    // Text output prints the summary and the XML.
    let output = run_ok(&["features", "triggers-render", "--asset", "1400000005"]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("triggers-render: asset 1400000005 — always-true mode, 1 trigger(s)"),
        "{stdout}"
    );
    assert!(
        stdout.contains("<Template>ConditionAlwaysTrue</Template>"),
        "{stdout}"
    );

    // Errors.
    let stderr = run_err(&["features", "triggers-render", "--asset", "not-a-guid"]);
    assert!(stderr.contains("invalid --asset"), "{stderr}");
    let stderr = run_err(&[
        "features",
        "triggers-render",
        "--asset",
        "1400000005",
        "--mode",
        "bogus",
    ]);
    assert!(stderr.contains("unknown --mode"), "{stderr}");
    let stderr = run_err(&[
        "features",
        "triggers-render",
        "--asset",
        "1400000005",
        "--unhide-amount",
        "5",
    ]);
    assert!(stderr.contains("requires --unhide-guid"), "{stderr}");
    let stderr = run_err(&[
        "features",
        "triggers-render",
        "--asset",
        "1400000005",
        "--name",
        "bad",
    ]);
    assert!(stderr.contains("expected GUID=NAME"), "{stderr}");
}

#[test]
fn guid_check_reports_used_collisions_duplicates_and_ranges() {
    let temp = tempdir().unwrap();
    let mods = temp.path().join("mods");
    let assets = |name: &str| {
        mods.join(name)
            .join("data/config/export/main/asset/assets.xml")
    };
    let mod_assets = |guids: &[&str]| -> String {
        let mut xml = String::from("<ModOps>");
        for guid in guids {
            xml.push_str(&format!(
                "<ModOp Type=\"replace\" GUID=\"{guid}\"><Asset><Template>Product</Template><Values><Standard><GUID>{guid}</GUID></Standard></Values></Asset></ModOp>"
            ));
        }
        xml.push_str("</ModOps>");
        xml
    };
    write_file(&assets("ModA"), mod_assets(&["1500000001", "1500000003"]));
    write_file(&assets("ModB"), mod_assets(&["1500000002", "1500000003"]));

    // Cache: 5 valid unique entries, one duplicate line and one invalid line.
    let cache = temp.path().join("guids.cache");
    write_file(
        &cache,
        "1700009001\r\n1500000001\r\n1500000001\r\nnot-a-guid\r\n150\r\n2120000000\r\n2147483647\r\n",
    );
    // Docklands texts: 1700009001 is already reserved (collision), 1500000002 is
    // new, 100 is below the base and ignored.
    let texts = temp.path().join("texts_english.xml");
    write_file(
        &texts,
        "<Texts>\
         <Text><GUID>1700009001</GUID><Text>Reserved shared</Text></Text>\
         <Text><GUID>1500000002</GUID><Text>Added</Text></Text>\
         <Text><GUID>100</GUID><Text>Below base</Text></Text>\
         </Texts>",
    );

    let asset_file = temp.path().join("extra-assets.xml");
    write_file(
        &asset_file,
        "<Assets>\
         <Asset><Values><Standard><GUID>1500000001</GUID><InfoDescription>1010017</InfoDescription></Standard></Values></Asset>\
         <Asset><Skin><SkinName>1500000001</SkinName><SkinDescription>1010196</SkinDescription></Skin><Values><Standard><GUID>2120000000</GUID></Standard></Values></Asset>\
         <Asset><Values><Standard><GUID>2147483647</GUID></Standard></Values></Asset>\
         </Assets>",
    );
    let texts_file = temp.path().join("texts_french.xml");
    write_file(
        &texts_file,
        "<Texts>\
         <Text><GUID>1500000002</GUID><Text>Bonjour</Text></Text>\
         <Text><GUID>1500000002</GUID><Text>Salut</Text></Text>\
         <Text><GUID>0</GUID><Text>Zero</Text></Text>\
         </Texts>",
    );

    let output = run_ok(&[
        "features",
        "guid-check",
        s(&mods),
        s(&cache),
        s(&asset_file),
        s(&texts_file),
        "--guid",
        "1500000001",
        "--guid",
        "1499999999",
        "--docklands-texts",
        s(&texts),
        "--json",
    ]);
    let report = json_stdout(&output);
    assert_eq!(report["base_guid"], 1_400_000_000u64);
    assert_eq!(report["guid_range"]["low"], 1_400_000_000u64);
    assert_eq!(report["guid_range"]["display_max"], 2_100_000_000u64);
    assert_eq!(
        report["guid_range"]["valid_max_exclusive"],
        2_147_483_647u64
    );

    // Used-GUID registry: 19 reserved + 1 Docklands text + 4 net cache entries.
    let used = &report["used"];
    assert_eq!(used["source"], "cache");
    assert_eq!(used["cache"].as_str().unwrap(), s(&cache));
    assert_eq!(used["docklands_texts"].as_str().unwrap(), s(&texts));
    assert_eq!(used["base_guid"], 1_400_000_000u64);
    assert_eq!(used["max_guid"], 4_294_967_295u64);
    assert_eq!(used["cache_entries"], 5);
    assert_eq!(used["reserved"], 19);
    assert_eq!(used["docklands_guids"], 1);
    assert_eq!(used["skipped_cache_lines"], 2);
    assert_eq!(used["total"], 24);
    let used_guids = used["guids"].as_array().unwrap();
    assert_eq!(used_guids.len(), 24);
    for expected in [
        150u64,
        1_500_000_001,
        1_500_000_002,
        1_700_009_001,
        2_147_483_647u64,
        2_120_000_000u64,
    ] {
        assert!(
            used_guids.iter().any(|guid| guid == expected),
            "missing used GUID {expected}: {used_guids:?}"
        );
    }
    let collisions = used["collisions"].as_array().unwrap();
    assert_eq!(collisions.len(), 1, "{collisions:?}");
    assert_eq!(collisions[0]["guid"], 1_700_009_001u64);
    let sources = collisions[0]["sources"].as_array().unwrap();
    assert_eq!(sources.len(), 3, "{sources:?}");
    for expected in ["legacy-builtin", "guids.cache", s(&texts)] {
        assert!(
            sources.iter().any(|source| source == expected),
            "missing collision source {expected}: {sources:?}"
        );
    }
    let range_problems = used["range_problems"].as_array().unwrap();
    assert_eq!(range_problems.len(), 3, "{range_problems:?}");
    let used_range = |guid: u64| -> String {
        range_problems
            .iter()
            .find(|entry| entry["guid"] == guid)
            .and_then(|entry| entry["reason"].as_str())
            .unwrap_or_else(|| panic!("missing range problem for {guid}: {range_problems:?}"))
            .to_owned()
    };
    assert_eq!(used_range(150), "below_base");
    assert_eq!(used_range(2_147_483_647), "above_valid_max");
    assert_eq!(used_range(2_120_000_000), "above_display_max");

    // Mods folder: GUIDCHECK matches plus SCANDOUBLEGUIDS cross-mod duplicate.
    let mods_json = report["mods"].as_array().unwrap();
    assert_eq!(mods_json.len(), 1);
    let dir = &mods_json[0];
    assert_eq!(dir["dir"].as_str().unwrap(), s(&mods));
    let check = &dir["guidcheck"];
    assert_eq!(
        check["check_guids"],
        serde_json::json!([1_500_000_001u64, 1_499_999_999u64])
    );
    assert_eq!(check["scanned"], 2);
    assert_eq!(
        check["matches"],
        serde_json::json!([{"guid": 1_500_000_001u64, "mod_name": "ModA"}])
    );
    assert_eq!(check["warnings"], serde_json::json!([]));
    let duplicates = &dir["duplicates"];
    assert_eq!(duplicates["mods_scanned"], 2);
    assert_eq!(duplicates["duplicate_count"], 1);
    assert_eq!(
        duplicates["duplicate_guids"][0],
        serde_json::json!({
            "guid": 1_500_000_003u64,
            "mod_name": "ModB",
            "first_mod": "ModA",
            "field": "GUID",
            "first_field": "GUID",
            "same_mod": false,
        })
    );
    assert_eq!(duplicates["skipped_sep_mods"], serde_json::json!([]));
    assert_eq!(duplicates["warnings"], serde_json::json!([]));

    // Positional files: cache, assets XML, texts XML.
    let files = report["files"].as_array().unwrap();
    assert_eq!(files.len(), 3);
    assert_eq!(files[0]["kind"], "cache");
    assert_eq!(files[0]["path"].as_str().unwrap(), s(&cache));
    assert_eq!(files[0]["entries"], 5);
    assert_eq!(files[0]["skipped_lines"], 2);
    assert_eq!(
        files[0]["used_guids"],
        serde_json::json!([
            150u64,
            1_500_000_001,
            1_700_009_001,
            2_120_000_000u64,
            2_147_483_647u64
        ])
    );
    assert_eq!(files[0]["duplicates"], serde_json::json!([]));
    let cache_range = files[0]["range_problems"].as_array().unwrap();
    assert_eq!(cache_range.len(), 3, "{cache_range:?}");
    assert!(
        cache_range
            .iter()
            .all(|entry| entry["fields"] == serde_json::json!(["cache"]))
    );

    assert_eq!(files[1]["kind"], "assets");
    assert_eq!(files[1]["path"].as_str().unwrap(), s(&asset_file));
    assert_eq!(files[1]["occurrences"], 6);
    assert_eq!(
        files[1]["used_guids"],
        serde_json::json!([
            1_010_017u64,
            1_010_196,
            1_500_000_001,
            2_120_000_000u64,
            2_147_483_647u64
        ])
    );
    assert_eq!(
        files[1]["duplicates"],
        serde_json::json!([{
            "guid": 1_500_000_001u64,
            "count": 2,
            "fields": ["Skin/SkinName", "Standard/GUID"],
        }])
    );
    let asset_range = files[1]["range_problems"].as_array().unwrap();
    assert_eq!(asset_range.len(), 4, "{asset_range:?}");
    let asset_problem = |guid: u64| -> &Value {
        asset_range
            .iter()
            .find(|entry| entry["guid"] == guid)
            .unwrap_or_else(|| panic!("missing asset range problem {guid}: {asset_range:?}"))
    };
    assert_eq!(asset_problem(1_010_017)["reason"], "below_base");
    assert_eq!(
        asset_problem(1_010_017)["fields"],
        serde_json::json!(["Standard/InfoDescription"])
    );
    assert_eq!(asset_problem(1_010_196)["reason"], "below_base");
    assert_eq!(
        asset_problem(1_010_196)["fields"],
        serde_json::json!(["Skin/SkinDescription"])
    );
    assert_eq!(asset_problem(2_147_483_647)["reason"], "above_valid_max");
    assert_eq!(asset_problem(2_120_000_000)["reason"], "above_display_max");
    assert_eq!(
        asset_problem(2_120_000_000)["fields"],
        serde_json::json!(["Standard/GUID"])
    );

    assert_eq!(files[2]["kind"], "texts");
    assert_eq!(files[2]["path"].as_str().unwrap(), s(&texts_file));
    assert_eq!(files[2]["occurrences"], 3);
    assert_eq!(
        files[2]["used_guids"],
        serde_json::json!([0u64, 1_500_000_002])
    );
    assert_eq!(
        files[2]["duplicates"],
        serde_json::json!([{
            "guid": 1_500_000_002u64,
            "count": 2,
            "fields": ["Text/GUID"],
        }])
    );
    assert_eq!(
        files[2]["range_problems"],
        serde_json::json!([{
            "guid": 0u64,
            "reason": "zero",
            "fields": ["Text/GUID"],
        }])
    );

    // Text output.
    let output = run_ok(&[
        "features",
        "guid-check",
        s(&mods),
        s(&cache),
        s(&asset_file),
        s(&texts_file),
        "--guid",
        "1500000001",
        "--docklands-texts",
        s(&texts),
    ]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("guid-check: 1 mods folder(s), 3 file(s), base 1400000000"),
        "{stdout}"
    );
    assert!(
        stdout.contains("used GUIDs: 24 (source cache, cache entries 5, reserved 19, docklands +1, skipped cache lines 2)"),
        "{stdout}"
    );
    assert!(stdout.contains("collision: 1700009001 <-"), "{stdout}");
    assert!(stdout.contains("range: 150 (below_base)"), "{stdout}");
    assert!(
        stdout.contains("guidcheck: 2 mod(s) scanned, 1 match(es)"),
        "{stdout}"
    );
    assert!(stdout.contains("match: 1500000001 in ModA"), "{stdout}");
    assert!(
        stdout.contains("duplicates: 2 mod(s) scanned, 1 duplicate(s)"),
        "{stdout}"
    );
    assert!(
        stdout.contains("duplicate: 1500000003 in ModB (GUID; first ModA GUID)"),
        "{stdout}"
    );
    assert!(stdout.contains("5 entries, 2 skipped line(s)"), "{stdout}");
    assert!(
        stdout.contains("6 occurrences, 5 unique GUID(s)"),
        "{stdout}"
    );
    assert!(
        stdout.contains("duplicate: 1500000001 x2 (Skin/SkinName, Standard/GUID)"),
        "{stdout}"
    );
    assert!(
        stdout.contains("range: 1010017 (below_base) — Standard/InfoDescription"),
        "{stdout}"
    );

    // --mods-dir alias with no cache: seeded registry and GUIDCHECK match.
    let report = json_stdout(&run_ok(&[
        "features",
        "guid-check",
        "--mods-dir",
        s(&mods),
        "--guid",
        "1500000002",
        "--json",
    ]));
    assert_eq!(report["used"]["source"], "seeded");
    assert_eq!(report["used"]["cache"], Value::Null);
    assert_eq!(report["used"]["total"], 19);
    assert_eq!(report["used"]["collisions"], serde_json::json!([]));
    assert_eq!(
        report["mods"][0]["guidcheck"]["matches"],
        serde_json::json!([{"guid": 1_500_000_002u64, "mod_name": "ModB"}])
    );
    assert_eq!(report["files"], serde_json::json!([]));

    // Errors and validation.
    let stderr = run_err(&["features", "guid-check"]);
    assert!(stderr.contains("at least one PATH"), "{stderr}");
    let stderr = run_err(&["features", "guid-check", s(&temp.path().join("missing"))]);
    assert!(stderr.contains("path not found"), "{stderr}");
    let bad_ext = temp.path().join("notes.bin");
    write_file(&bad_ext, "x");
    let stderr = run_err(&["features", "guid-check", s(&bad_ext)]);
    assert!(stderr.contains("unsupported input file"), "{stderr}");
    let stderr = run_err(&["features", "guid-check", s(&mods), "--guid", "not-a-guid"]);
    assert!(stderr.contains("invalid --guid"), "{stderr}");
    let stderr = run_err(&["features", "guid-check", s(&mods), "--base-guid", "0"]);
    assert!(stderr.contains("--base-guid"), "{stderr}");
    let stderr = run_err(&[
        "features",
        "guid-check",
        "--mods-dir",
        s(&mods),
        "--cache",
        s(&temp.path().join("missing.cache")),
    ]);
    assert!(stderr.contains("cache file not found"), "{stderr}");
    let stderr = run_err(&[
        "features",
        "guid-check",
        s(&mods),
        "--docklands-texts",
        s(&temp.path().join("missing.xml")),
    ]);
    assert!(
        stderr.contains("docklands texts file not found"),
        "{stderr}"
    );
    let not_dir = temp.path().join("file-as-root.txt");
    write_file(&not_dir, "1\r\n");
    let stderr = run_err(&["features", "guid-check", "--mods-dir", s(&not_dir)]);
    assert!(
        stderr.contains("mods folder is not a directory"),
        "{stderr}"
    );
    let malformed = temp.path().join("bad.xml");
    write_file(&malformed, "<!DOCTYPE Assets><Assets></Assets>");
    let stderr = run_err(&["features", "guid-check", s(&malformed)]);
    assert!(stderr.contains("cannot parse XML"), "{stderr}");
}

#[test]
fn costs_inspects_slots_previews_modops_and_resolves_templates() {
    let temp = tempdir().unwrap();
    let asset_file = temp.path().join("factory.xml");
    write_file(
        &asset_file,
        r#"<ModOps>
  <ModOp Type="replace" GUID="1500000001">
    <Asset>
      <Template>Factory</Template>
      <Values>
        <Standard><GUID>1500000001</GUID></Standard>
        <Building><AssociatedRegions>Africa</AssociatedRegions></Building>
        <Cost>
          <Costs>
            <Item><Ingredient>1010017</Ingredient><Amount>10</Amount></Item>
            <Item><Ingredient>1010196</Ingredient><Amount>20</Amount></Item>
            <Item><Ingredient>114356</Ingredient></Item>
            <Item><Ingredient>1010207</Ingredient><Amount>0</Amount></Item>
          </Costs>
        </Cost>
        <Maintenance>
          <Maintenances>
            <Item><Product>1010017</Product><Amount>5</Amount></Item>
            <Item><Product>1010196</Product><Amount>3</Amount></Item>
          </Maintenances>
        </Maintenance>
      </Values>
    </Asset>
  </ModOp>
</ModOps>"#,
    );

    let report = json_stdout(&run_ok(&[
        "features",
        "costs",
        s(&asset_file),
        "--preview",
        "--json",
    ]));
    assert_eq!(report["file"].as_str().unwrap(), s(&asset_file));
    assert_eq!(report["editor_file"].as_str().unwrap(), s(&asset_file));
    assert_eq!(report["regions"], "Africa");
    assert_eq!(report["africa"], true);

    // StandaloneCosts (loaded through CostEditor::load): raw slots 1..=6.
    let standalone = &report["standalone"];
    assert_eq!(standalone["active_slots"], 4);
    let standalone_slots = standalone["slots"].as_array().unwrap();
    assert_eq!(standalone_slots.len(), 6);
    assert_eq!(
        standalone_slots[0],
        serde_json::json!({"slot": 1, "ingredient": "1010017", "amount": "10", "empty": false})
    );
    assert_eq!(
        standalone_slots[2],
        serde_json::json!({"slot": 3, "ingredient": "114356", "amount": "", "empty": false})
    );
    // StandaloneCosts keeps the raw zero amount; FarmFactoryCosts clears it.
    assert_eq!(
        standalone_slots[3],
        serde_json::json!({"slot": 4, "ingredient": "1010207", "amount": "0", "empty": false})
    );
    assert_eq!(standalone_slots[4]["empty"], true);

    // FarmFactoryCosts panel: 4 ingredients, 2 maintenance slots.
    let farm = &report["farm_factory"];
    assert_eq!(farm["active_ingredients"], 4);
    assert_eq!(farm["active_maintenance"], 2);
    let ingredients = farm["ingredients"].as_array().unwrap();
    assert_eq!(ingredients.len(), 6);
    assert_eq!(
        ingredients[2],
        serde_json::json!({"slot": 3, "ingredient": "114356", "amount": "", "empty": false})
    );
    assert_eq!(
        ingredients[3],
        serde_json::json!({"slot": 4, "ingredient": "1010207", "amount": "", "empty": false})
    );
    assert_eq!(ingredients[4]["empty"], true);
    let maintenance = farm["maintenance"].as_array().unwrap();
    assert_eq!(maintenance.len(), 2);
    assert_eq!(
        maintenance[0],
        serde_json::json!({
            "slot": 1,
            "product": "1010017",
            "amount": "5",
            "empty": false,
            "inactive_amount": "2.5",
        })
    );
    assert_eq!(
        maintenance[1],
        serde_json::json!({
            "slot": 2,
            "product": "1010196",
            "amount": "3",
            "empty": false,
            "inactive_amount": null,
        })
    );
    assert_eq!(report["resolved_template"], Value::Null);

    // In-memory ModOps preview (write_modop_costs; nothing written).
    let preview = &report["preview"];
    assert_eq!(preview["items_written"], 4);
    assert_eq!(preview["maintenance_written"], 2);
    assert_eq!(preview["influence_cost_type_written"], false);
    assert_eq!(preview["influence_cost_points_written"], false);
    assert_eq!(preview["warnings"], serde_json::json!([]));
    let xml = preview["xml"].as_str().unwrap();
    assert!(xml.contains("<ModOps>"), "{xml}");
    assert!(xml.contains("<Cost>"), "{xml}");
    assert!(xml.contains("<Ingredient>1010017</Ingredient>"), "{xml}");
    assert!(xml.contains("<Ingredient>1010207</Ingredient>"), "{xml}");
    assert!(xml.contains("<Maintenance>"), "{xml}");
    assert!(xml.contains("<Product>1010017</Product>"), "{xml}");
    assert!(
        xml.contains("<InactiveAmount>2.5</InactiveAmount>"),
        "{xml}"
    );
    assert!(xml.contains("<Product>1010196</Product>"), "{xml}");
    assert!(xml.contains("<Amount>10</Amount>"), "{xml}");
    assert!(!xml.contains("<Amount>0</Amount>"), "{xml}");

    // Text output with preview.
    let output = run_ok(&["features", "costs", s(&asset_file), "--preview"]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains(
            "standalone 4/6 slot(s), farm/factory 4 ingredient(s), 2 maintenance slot(s)"
        ),
        "{stdout}"
    );
    assert!(stdout.contains("regions: Africa [africa]"), "{stdout}");
    assert!(stdout.contains("standalone 4: 1010207 x 0"), "{stdout}");
    assert!(stdout.contains("ingredient 3: 114356 x -"), "{stdout}");
    assert!(
        stdout.contains("maintenance 1: 1010017 x 5 (inactive 2.5)"),
        "{stdout}"
    );
    assert!(
        stdout.contains("preview: 4 item(s), 2 maintenance written"),
        "{stdout}"
    );
    assert!(
        stdout.contains("<InactiveAmount>2.5</InactiveAmount>"),
        "{stdout}"
    );

    // Without --preview no preview block is emitted.
    let report = json_stdout(&run_ok(&["features", "costs", s(&asset_file), "--json"]));
    assert_eq!(report["preview"], Value::Null);

    // Standalone-only cost template (/Costs without /Asset/Values).
    let standalone_file = temp.path().join("docklands-costs.xml");
    write_file(
        &standalone_file,
        "<Root><Costs><Item><Ingredient>1010196</Ingredient><Amount>2</Amount></Item></Costs></Root>",
    );
    let report = json_stdout(&run_ok(&[
        "features",
        "costs",
        s(&standalone_file),
        "--json",
    ]));
    assert_eq!(report["standalone"]["active_slots"], 1);
    assert_eq!(report["standalone"]["slots"][0]["ingredient"], "1010196");
    assert_eq!(report["standalone"]["slots"][0]["amount"], "2");
    assert_eq!(report["farm_factory"]["active_ingredients"], 0);
    assert_eq!(report["farm_factory"]["active_maintenance"], 0);
    assert_eq!(report["regions"], "");
    assert_eq!(report["africa"], false);
    assert_eq!(report["preview"], Value::Null);
    let output = run_ok(&["features", "costs", s(&standalone_file)]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("regions: (none)"), "{stdout}");
    assert!(stdout.contains("standalone 1: 1010196 x 2"), "{stdout}");

    // resolve_default_template: GUID prefix lookup and direct file path.
    let templates = temp.path().join("_tAll");
    let template = templates.join("601470 [Speicherstadt].xml");
    write_file(
        &template,
        r#"<ModOps><ModOp Type="replace" GUID="601470"><Asset><Template>Factory</Template><Values><Standard><GUID>601470</GUID></Standard><Cost><Costs><Item><Ingredient>1010196</Ingredient><Amount>7</Amount></Item></Costs></Cost></Values></Asset></ModOp></ModOps>"#,
    );
    write_file(
        &templates.join("601471 [Other].xml"),
        r#"<ModOps><ModOp Type="replace" GUID="601471"><Asset><Template>Factory</Template><Values><Cost><Costs><Item><Ingredient>114356</Ingredient><Amount>9</Amount></Item></Costs></Cost></Values></Asset></ModOp></ModOps>"#,
    );
    let report = json_stdout(&run_ok(&[
        "features",
        "costs",
        "--resolve",
        "601470",
        "--templates-dir",
        s(&templates),
        "--json",
    ]));
    assert_eq!(report["file"].as_str().unwrap(), s(&template));
    assert_eq!(report["editor_file"].as_str().unwrap(), s(&template));
    assert_eq!(
        report["resolved_template"],
        serde_json::json!({
            "input": "601470",
            "templates_dir": s(&templates),
            "path": s(&template),
        })
    );
    assert_eq!(report["farm_factory"]["active_ingredients"], 1);
    assert_eq!(
        report["farm_factory"]["ingredients"][0]["ingredient"],
        "1010196"
    );
    assert_eq!(report["farm_factory"]["ingredients"][0]["amount"], "7");

    let report = json_stdout(&run_ok(&[
        "features",
        "costs",
        s(&asset_file),
        "--resolve",
        s(&template),
        "--templates-dir",
        s(&templates),
        "--json",
    ]));
    assert_eq!(report["file"].as_str().unwrap(), s(&asset_file));
    assert_eq!(
        report["resolved_template"]["path"].as_str().unwrap(),
        s(&template)
    );
    let output = run_ok(&[
        "features",
        "costs",
        "--resolve",
        "601470",
        "--templates-dir",
        s(&templates),
    ]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("resolved template:"), "{stdout}");
    assert!(stdout.contains("601470 [Speicherstadt].xml"), "{stdout}");

    // Errors and validation.
    let stderr = run_err(&["features", "costs"]);
    assert!(stderr.contains("a cost FILE or --resolve"), "{stderr}");
    let stderr = run_err(&["features", "costs", s(&temp.path().join("missing.xml"))]);
    assert!(stderr.contains("cost file not found"), "{stderr}");
    let stderr = run_err(&["features", "costs", "--resolve", "601470"]);
    assert!(
        stderr.contains("--resolve requires --templates-dir"),
        "{stderr}"
    );
    let stderr = run_err(&[
        "features",
        "costs",
        "--resolve",
        "999999",
        "--templates-dir",
        s(&templates),
    ]);
    assert!(stderr.contains("cannot resolve cost template"), "{stderr}");
    let stderr = run_err(&[
        "features",
        "costs",
        s(&asset_file),
        "--templates-dir",
        s(&temp.path().join("missing-templates")),
    ]);
    assert!(stderr.contains("templates folder not found"), "{stderr}");
    let bad = temp.path().join("bad-cost.xml");
    write_file(&bad, "<!DOCTYPE ModOps><ModOps/>");
    let stderr = run_err(&["features", "costs", s(&bad)]);
    assert!(stderr.contains("cannot parse XML"), "{stderr}");
}

#[test]
fn guid_release_preview_reports_released_and_added_guids() {
    let temp = tempdir().unwrap();
    let xml_dir = temp.path().join("_tAll");
    fs::create_dir_all(&xml_dir).unwrap();
    let wrapper = |guid: &str, info: &str| -> String {
        format!(
            "<ModOps><ModOp Type=\"replace\" GUID=\"{guid}\"><Asset><Template>Product</Template><Values><Standard><GUID>{guid}</GUID><InfoDescription>{info}</InfoDescription></Standard></Values></Asset></ModOp></ModOps>"
        )
    };
    write_file(
        &xml_dir.join("1500000001 [ModA_MOD].xml"),
        wrapper("1500000001", "1010017"),
    );
    // Ignored: not a *_MOD].xml name, and hidden names are skipped.
    write_file(&xml_dir.join("notes.xml"), wrapper("1500000099", "1010017"));
    write_file(
        &xml_dir.join(".1500000010_MOD].xml"),
        wrapper("1500000010", "1010017"),
    );

    let game_mods = temp.path().join("game-mods");
    write_file(
        &game_mods.join("ModGame/data/config/export/main/asset/assets.xml"),
        "<ModOps><ModOp Type=\"replace\" GUID=\"1500000002\"><Asset><Template>Product</Template><Values><Standard><GUID>1500000002</GUID></Standard></Values><Skin><SkinName>1500000005</SkinName></Skin></Asset></ModOp></ModOps>",
    );
    let target_mods = temp.path().join("new_mods");
    write_file(
        &target_mods.join("_ModTarget/data/config/export/main/asset/assets.xml"),
        wrapper("1500000003", "1010017"),
    );

    let cache = temp.path().join("guids.cache");
    write_file(
        &cache,
        "1500000001\r\n1500000002\r\n1500000003\r\n1500000099\r\n1700009001\r\n",
    );
    let docklands = temp.path().join("texts_english.xml");
    write_file(
        &docklands,
        "<Texts><Text><GUID>1500000006</GUID><Text>Docklands</Text></Text></Texts>",
    );

    let args = [
        "features",
        "guid-release-preview",
        "--cache",
        s(&cache),
        "--modtool-xml-dir",
        s(&xml_dir),
        "--game-mods-dir",
        s(&game_mods),
        "--target-mods-dir",
        s(&target_mods),
        "--target-prefix",
        "_",
        "--docklands-texts",
        s(&docklands),
    ];
    let mut json_args = args.to_vec();
    json_args.push("--json");
    let report = json_stdout(&run_ok(&json_args));
    assert_eq!(report["dry_run"], true);
    assert_eq!(report["written"], false);
    assert_eq!(report["cache"].as_str().unwrap(), s(&cache));
    assert_eq!(report["base_guid"], 1_400_000_000u64);
    assert_eq!(report["max_guid"], 4_294_967_295u64);
    assert_eq!(report["previous"]["source"], "cache");
    assert_eq!(report["previous"]["cache_entries"], 5);
    assert_eq!(report["previous"]["reserved"], 19);
    assert_eq!(report["previous"]["docklands_guids"], 1);
    assert_eq!(report["previous"]["skipped_cache_lines"], 0);
    assert_eq!(report["previous"]["total"], 24);
    assert_eq!(
        report["roots"]["modtool_xml_dir"].as_str().unwrap(),
        s(&xml_dir)
    );
    assert_eq!(
        report["roots"]["game_mods_dir"].as_str().unwrap(),
        s(&game_mods)
    );
    assert_eq!(
        report["roots"]["target_mods_dir"].as_str().unwrap(),
        s(&target_mods)
    );
    assert_eq!(report["roots"]["target_prefix"], "_");
    assert_eq!(
        report["roots"]["docklands_texts"].as_str().unwrap(),
        s(&docklands)
    );
    assert_eq!(report["scanned_files"], 3);
    assert_eq!(report["released_count"], 1);
    assert_eq!(report["released"], serde_json::json!([1_500_000_099u64]));
    assert_eq!(report["added_count"], 1);
    assert_eq!(report["added"], serde_json::json!([1_500_000_005u64]));
    assert_eq!(report["rebuilt_total"], 24);
    assert_eq!(report["warnings"], serde_json::json!([]));

    // Text output.
    let output = run_ok(&args);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("guid-release-preview: dry run — nothing written"),
        "{stdout}"
    );
    assert!(stdout.contains("previous total 24)"), "{stdout}");
    assert!(stdout.contains("scanned files: 3"), "{stdout}");
    assert!(stdout.contains("released (1): 1500000099"), "{stdout}");
    assert!(stdout.contains("added (1): 1500000005"), "{stdout}");
    assert!(stdout.contains("rebuilt total: 24"), "{stdout}");

    // Errors and validation.
    let stderr = run_err(&["features", "guid-release-preview"]);
    assert!(stderr.contains("--cache"), "{stderr}");
    let stderr = run_err(&["features", "guid-release-preview", "--cache", s(&cache)]);
    assert!(
        stderr.contains("at least one of --modtool-xml-dir"),
        "{stderr}"
    );
    let stderr = run_err(&[
        "features",
        "guid-release-preview",
        "--cache",
        s(&temp.path().join("missing.cache")),
        "--modtool-xml-dir",
        s(&xml_dir),
    ]);
    assert!(stderr.contains("cache file not found"), "{stderr}");
    let stderr = run_err(&[
        "features",
        "guid-release-preview",
        "--cache",
        s(&cache),
        "--game-mods-dir",
        s(&temp.path().join("missing-mods")),
    ]);
    assert!(
        stderr.contains("game mods folder is not a directory"),
        "{stderr}"
    );
    let stderr = run_err(&[
        "features",
        "guid-release-preview",
        "--cache",
        s(&cache),
        "--modtool-xml-dir",
        s(&xml_dir),
        "--base-guid",
        "0",
    ]);
    assert!(stderr.contains("--base-guid"), "{stderr}");
    let stderr = run_err(&[
        "features",
        "guid-release-preview",
        "--cache",
        s(&cache),
        "--modtool-xml-dir",
        s(&xml_dir),
        "--docklands-texts",
        s(&temp.path().join("missing.xml")),
    ]);
    assert!(
        stderr.contains("docklands texts file not found"),
        "{stderr}"
    );
}

#[test]
fn translation_reset_uses_legacy_seed_and_guards_outputs() {
    let temp = tempdir().unwrap();
    let app = temp.path().join("app");
    let seed_path = app.join("res").join("trans_ger.xml");
    let seed_xml = "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<Translations>\n\t<Item>\n\t\t<gui>File</gui>\n\t\t<trans>Datei</trans>\n\t</Item>\n\t<Item>\n\t\t<gui>Close</gui>\n\t\t<trans>Schließen</trans>\n\t</Item>\n</Translations>\n";
    write_file(&seed_path, seed_xml);

    // German reset copies the legacy seed bytes byte-for-byte.
    let out_ger = temp.path().join("out/trans_ger.xml");
    let report = json_stdout(&run_ok(&[
        "features",
        "translation-reset",
        "--app-dir",
        s(&app),
        "--out",
        s(&out_ger),
        "--json",
    ]));
    assert_eq!(report["out"].as_str().unwrap(), s(&out_ger));
    assert_eq!(report["seed"].as_str().unwrap(), s(&seed_path));
    assert_eq!(report["language"], "ger");
    assert_eq!(report["language_name"], "German");
    assert_eq!(report["replaced_existing"], false);
    assert_eq!(report["copied_legacy_seed"], true);
    assert_eq!(report["added"], 0);
    assert_eq!(fs::read(&out_ger).unwrap(), seed_xml.as_bytes());

    // Non-German reset discards edits and rebuilds a fresh skeleton.
    let out_eng = temp.path().join("out/trans_eng.xml");
    write_file(
        &out_eng,
        "<Translations><Item><gui>File</gui><trans>Fichier</trans></Item><Item><gui>Custom</gui><trans>X</trans></Item></Translations>",
    );
    let stderr = run_err(&[
        "features",
        "translation-reset",
        "--seed",
        s(&seed_path),
        "--out",
        s(&out_eng),
    ]);
    assert!(stderr.contains("output file already exists"), "{stderr}");
    let report = json_stdout(&run_ok(&[
        "features",
        "translation-reset",
        "--seed",
        s(&seed_path),
        "--out",
        s(&out_eng),
        "--overwrite",
        "--json",
    ]));
    assert_eq!(report["language"], "eng");
    assert_eq!(report["language_name"], "English");
    assert_eq!(report["replaced_existing"], true);
    assert_eq!(report["copied_legacy_seed"], false);
    assert_eq!(report["added"], 2);
    let text = fs::read_to_string(&out_eng).unwrap();
    assert!(text.contains("<gui>File</gui>"), "{text}");
    assert!(text.contains("<trans>File</trans>"), "{text}");
    assert!(text.contains("<gui>Close</gui>"), "{text}");
    assert!(!text.contains("Fichier"), "{text}");
    assert!(!text.contains("Custom"), "{text}");

    // Explicit --lang works when the output name has no trans_<suffix>.xml form.
    let custom_out = temp.path().join("out/custom.xml");
    let report = json_stdout(&run_ok(&[
        "features",
        "translation-reset",
        "--seed",
        s(&seed_path),
        "--out",
        s(&custom_out),
        "--lang",
        "eng",
        "--json",
    ]));
    assert_eq!(report["language"], "eng");
    assert_eq!(report["copied_legacy_seed"], false);
    assert_eq!(report["added"], 2);

    // Text output.
    let output = run_ok(&[
        "features",
        "translation-reset",
        "--app-dir",
        s(&app),
        "--out",
        s(&out_ger),
        "--overwrite",
    ]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("translation-reset: replaced"), "{stdout}");
    assert!(stdout.contains("legacy German seed copy"), "{stdout}");
    let output = run_ok(&[
        "features",
        "translation-reset",
        "--seed",
        s(&seed_path),
        "--out",
        s(&out_eng),
        "--overwrite",
    ]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("translation-reset: reset"), "{stdout}");
    assert!(stdout.contains("eng, 2 seeded GUI entries"), "{stdout}");

    // Guards: never write into the seed/app-dir tree.
    let stderr = run_err(&[
        "features",
        "translation-reset",
        "--seed",
        s(&seed_path),
        "--out",
        s(&seed_path),
        "--overwrite",
    ]);
    assert!(
        stderr.contains("refusing to write into the input tree"),
        "{stderr}"
    );
    let app_out = app.join("trans_eng.xml");
    let stderr = run_err(&[
        "features",
        "translation-reset",
        "--app-dir",
        s(&app),
        "--out",
        s(&app_out),
    ]);
    assert!(
        stderr.contains("refusing to write into the input app tree"),
        "{stderr}"
    );
    assert!(!app_out.exists());
    assert_eq!(fs::read(&seed_path).unwrap(), seed_xml.as_bytes());

    // Errors and validation.
    let stderr = run_err(&[
        "features",
        "translation-reset",
        "--out",
        s(&temp.path().join("out/trans_eng.xml")),
    ]);
    assert!(
        stderr.contains("--seed <trans_ger.xml> or --app-dir"),
        "{stderr}"
    );
    let stderr = run_err(&[
        "features",
        "translation-reset",
        "--seed",
        s(&temp.path().join("missing/trans_ger.xml")),
        "--out",
        s(&temp.path().join("out/trans_eng.xml")),
    ]);
    assert!(
        stderr.contains("seed translation file not found"),
        "{stderr}"
    );
    let wrong_name = temp.path().join("seed/other.xml");
    write_file(&wrong_name, seed_xml);
    let stderr = run_err(&[
        "features",
        "translation-reset",
        "--seed",
        s(&wrong_name),
        "--out",
        s(&temp.path().join("out/trans_eng.xml")),
    ]);
    assert!(
        stderr.contains("legacy German seed file name trans_ger.xml"),
        "{stderr}"
    );
    let stderr = run_err(&[
        "features",
        "translation-reset",
        "--seed",
        s(&seed_path),
        "--out",
        s(&temp.path().join("out/lang.xml")),
    ]);
    assert!(stderr.contains("cannot infer target language"), "{stderr}");
    let stderr = run_err(&[
        "features",
        "translation-reset",
        "--seed",
        s(&seed_path),
        "--out",
        s(&temp.path().join("out/trans_eng.xml")),
        "--lang",
        "bogus",
    ]);
    assert!(stderr.contains("invalid --lang"), "{stderr}");
    let dir_out = temp.path().join("dir-out/trans_eng.xml");
    fs::create_dir_all(&dir_out).unwrap();
    let stderr = run_err(&[
        "features",
        "translation-reset",
        "--seed",
        s(&seed_path),
        "--out",
        s(&dir_out),
    ]);
    assert!(stderr.contains("output path is a directory"), "{stderr}");
    let empty_seed_dir = temp.path().join("empty-seed");
    let empty_seed = empty_seed_dir.join("trans_ger.xml");
    write_file(&empty_seed, "<Translations></Translations>");
    let stderr = run_err(&[
        "features",
        "translation-reset",
        "--seed",
        s(&empty_seed),
        "--out",
        s(&temp.path().join("out2/trans_eng.xml")),
    ]);
    assert!(stderr.contains("cannot reset translation file"), "{stderr}");
}

fn cli_scratch_dir() -> tempfile::TempDir {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp/cli-features");
    fs::create_dir_all(&root).unwrap();
    tempfile::Builder::new()
        .prefix("features-test-")
        .tempdir_in(&root)
        .unwrap()
}

#[test]
fn translation_refresh_cli_loads_mod_texts_and_reports() {
    let scratch = cli_scratch_dir();
    let root = scratch.path().join("new_mods");
    write_file(
        &root.join("_mod_a/data/config/gui/texts_english.xml"),
        "<TextExport><Texts>\
         <Text><GUID>500</GUID><Text>Hello</Text></Text>\
         <Text><GUID>1400000001</GUID><Text>Mod Name</Text></Text>\
         </Texts></TextExport>",
    );
    write_file(
        &root.join("_mod_a/data/config/gui/texts_german.xml"),
        "<TextExport><Texts>\
         <Text><GUID>500</GUID><Text>Hallo</Text></Text>\
         <Text><GUID>1400000001</GUID><Text>Mod Name DE</Text></Text>\
         </Texts></TextExport>",
    );
    let mod_b_texts = "<TextExport><Texts>\
         <Text><GUID>500</GUID><Text>Hello override</Text></Text>\
         <Text><GUID>600</GUID><Text>[AssetData(500) Text]</Text></Text>\
         <Text><GUID></GUID><Text>Empty guid</Text></Text>\
         <Text><GUID>700</GUID></Text>\
         </Texts></TextExport>";
    write_file(
        &root.join("_mod_b/data/config/gui/texts_english.xml"),
        mod_b_texts,
    );
    write_file(
        &root.join("_mod_empty/data/config/export/main/asset/assets.xml"),
        "<ModOps/>",
    );
    write_file(
        &root.join("-disabled/data/config/gui/texts_english.xml"),
        "<TextExport><Texts><Text><GUID>701</GUID><Text>Disabled</Text></Text></Texts></TextExport>",
    );
    write_file(
        &root.join(".hidden/data/config/gui/texts_english.xml"),
        "<TextExport><Texts><Text><GUID>702</GUID><Text>Hidden</Text></Text></Texts></TextExport>",
    );
    write_file(&root.join("notes.txt"), "not a folder");

    // Default scan: 3 folders (enabled dirs), 2 loaded, 1 missing; _mod_b
    // overrides GUID 500 and resolves one [AssetData] placeholder.
    let output = run_ok(&[
        "features",
        "translation-refresh",
        "--root",
        s(&root),
        "--game-language",
        "english",
        "--json",
    ]);
    let report = json_stdout(&output);
    assert_eq!(report["root"].as_str().unwrap(), s(&root));
    assert_eq!(report["direct"], false);
    assert_eq!(report["game_language"], "english");
    assert_eq!(report["texts_file"], Value::Null);
    assert_eq!(report["seeded_entries"], 0);
    assert_eq!(report["dictionary_entries"], 3);
    assert_eq!(report["folders_scanned"], 3);
    assert_eq!(report["files_loaded"], 2);
    assert_eq!(report["missing_files"], 1);
    assert_eq!(report["errors"].as_array().unwrap().len(), 0);
    assert_eq!(report["entries_updated"], 4);
    assert_eq!(report["replaced_existing"], 1);
    assert_eq!(report["skipped_entries"], 2);
    assert_eq!(report["asset_data_replaced"], 1);
    assert_eq!(report["used_guids"], serde_json::json!(["1400000001"]));

    // Text output carries all requested counters.
    let output = run_ok(&[
        "features",
        "translation-refresh",
        "--root",
        s(&root),
        "--game-language",
        "english",
    ]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("translation-refresh:"), "{stdout}");
    assert!(stdout.contains("3 folder(s) scanned"), "{stdout}");
    assert!(
        stdout.contains("2 loaded, 1 missing, 0 error(s)"),
        "{stdout}"
    );
    assert!(
        stdout.contains("4 updated, 1 replaced existing, 2 skipped, 1 asset replacement(s)"),
        "{stdout}"
    );
    assert!(stdout.contains("new GUIDs (1): 1400000001"), "{stdout}");

    // German picks texts_german.xml only.
    let output = run_ok(&[
        "features",
        "translation-refresh",
        "--root",
        s(&root),
        "--game-language",
        "german",
        "--json",
    ]);
    let report = json_stdout(&output);
    assert_eq!(report["game_language"], "german");
    assert_eq!(report["folders_scanned"], 3);
    assert_eq!(report["files_loaded"], 1);
    assert_eq!(report["missing_files"], 2);
    assert_eq!(report["entries_updated"], 2);
    assert_eq!(report["replaced_existing"], 0);
    assert_eq!(report["used_guids"], serde_json::json!(["1400000001"]));
    assert_eq!(report["dictionary_entries"], 2);

    // --direct treats the root as a single mod folder ($DIRECT = 1).
    let output = run_ok(&[
        "features",
        "translation-refresh",
        "--root",
        s(&root.join("_mod_a")),
        "--direct",
        "--json",
    ]);
    let report = json_stdout(&output);
    assert_eq!(report["direct"], true);
    assert_eq!(report["folders_scanned"], 1);
    assert_eq!(report["files_loaded"], 1);
    assert_eq!(report["missing_files"], 0);
    assert_eq!(report["entries_updated"], 2);

    // --texts seeds the dictionary, so overridden keys count as replaced.
    let game_texts = scratch.path().join("texts_english.xml");
    write_file(
        &game_texts,
        "<Texts>\
         <Text><GUID>500</GUID><Text>Original</Text></Text>\
         <Text><GUID>999</GUID><Text>Only game</Text></Text>\
         </Texts>",
    );
    let output = run_ok(&[
        "features",
        "translation-refresh",
        "--root",
        s(&root),
        "--texts",
        s(&game_texts),
        "--json",
    ]);
    let report = json_stdout(&output);
    assert_eq!(report["texts_file"].as_str().unwrap(), s(&game_texts));
    assert_eq!(report["seeded_entries"], 2);
    assert_eq!(report["dictionary_entries"], 4);
    assert_eq!(report["entries_updated"], 4);
    assert_eq!(report["replaced_existing"], 2);

    // --app-dir derives <app-dir>/new_mods and seeds from source_xml.
    let app = scratch.path().join("app");
    write_file(
        &app.join("new_mods/_app_mod/data/config/gui/texts_english.xml"),
        "<TextExport><Texts><Text><GUID>800</GUID><Text>App mod</Text></Text></Texts></TextExport>",
    );
    write_file(
        &app.join("source_xml/texts_english.xml"),
        "<Texts><Text><GUID>500</GUID><Text>Original</Text></Text></Texts>",
    );
    let output = run_ok(&[
        "features",
        "translation-refresh",
        "--app-dir",
        s(&app),
        "--json",
    ]);
    let report = json_stdout(&output);
    assert_eq!(report["root"].as_str().unwrap(), s(&app.join("new_mods")));
    assert_eq!(
        report["texts_file"].as_str().unwrap(),
        s(&app.join("source_xml").join("texts_english.xml"))
    );
    assert_eq!(report["seeded_entries"], 1);
    assert_eq!(report["dictionary_entries"], 2);
    assert_eq!(report["folders_scanned"], 1);
    assert_eq!(report["files_loaded"], 1);
    assert_eq!(report["entries_updated"], 1);
    assert_eq!(report["replaced_existing"], 0);

    // --anno-dir derives <anno-dir>/mods without seeding game texts.
    let anno = scratch.path().join("Anno1800");
    write_file(
        &anno.join("mods/_anno_mod/data/config/gui/texts_english.xml"),
        "<TextExport><Texts><Text><GUID>801</GUID><Text>Anno mod</Text></Text></Texts></TextExport>",
    );
    let output = run_ok(&[
        "features",
        "translation-refresh",
        "--anno-dir",
        s(&anno),
        "--json",
    ]);
    let report = json_stdout(&output);
    assert_eq!(report["root"].as_str().unwrap(), s(&anno.join("mods")));
    assert_eq!(report["texts_file"], Value::Null);
    assert_eq!(report["folders_scanned"], 1);
    assert_eq!(report["files_loaded"], 1);
    assert_eq!(report["dictionary_entries"], 1);

    // Malformed language file: reported in errors, remaining folders load.
    let bad_root = scratch.path().join("bad_new_mods");
    write_file(
        &bad_root.join("_good/data/config/gui/texts_english.xml"),
        "<TextExport><Texts><Text><GUID>802</GUID><Text>Good</Text></Text></Texts></TextExport>",
    );
    write_file(
        &bad_root.join("_bad/data/config/gui/texts_english.xml"),
        "<!DOCTYPE TextExport [<!ENTITY x \"y\">]><TextExport/>",
    );
    let output = run_ok(&[
        "features",
        "translation-refresh",
        "--root",
        s(&bad_root),
        "--json",
    ]);
    let report = json_stdout(&output);
    assert_eq!(report["folders_scanned"], 2);
    assert_eq!(report["files_loaded"], 1);
    assert_eq!(report["errors"].as_array().unwrap().len(), 1);
    assert!(
        report["errors"][0]["path"]
            .as_str()
            .unwrap()
            .contains("_bad")
    );
    assert!(!report["errors"][0]["message"].as_str().unwrap().is_empty());
    let stdout = String::from_utf8_lossy(
        &run_ok(&["features", "translation-refresh", "--root", s(&bad_root)]).stdout,
    )
    .into_owned();
    assert!(stdout.contains("error:"), "{stdout}");

    // Edge/error inputs.
    assert!(
        run_err(&["features", "translation-refresh"]).contains("one of --root"),
        "missing root flags must error"
    );
    assert!(
        run_err(&[
            "features",
            "translation-refresh",
            "--root",
            s(&scratch.path().join("missing")),
        ])
        .contains("mod folder root not found")
    );
    assert!(
        run_err(&[
            "features",
            "translation-refresh",
            "--root",
            s(&root),
            "--game-language",
            "bad/lang",
        ])
        .contains("invalid --game-language")
    );
    assert!(
        run_err(&[
            "features",
            "translation-refresh",
            "--root",
            s(&root),
            "--texts",
            s(&scratch.path().join("missing_texts.xml")),
        ])
        .contains("texts file not found")
    );
    assert!(
        run_err(&[
            "features",
            "translation-refresh",
            "--app-dir",
            s(&scratch.path().join("missing_app")),
        ])
        .contains("app folder not found")
    );
    assert!(
        run_err(&[
            "features",
            "translation-refresh",
            "--anno-dir",
            s(&scratch.path().join("missing_anno")),
        ])
        .contains("Anno folder is not a directory")
    );

    // Read-only: mod language files are untouched.
    assert_eq!(
        fs::read_to_string(root.join("_mod_b/data/config/gui/texts_english.xml")).unwrap(),
        mod_b_texts
    );
}

#[test]
fn regions_show_cli_reports_raw_translated_and_region_numbers() {
    let scratch = cli_scratch_dir();
    let app = scratch.path().join("app");
    let cache = app.join("Temp").join("regions.cache");
    let gui_file = app.join("local").join("trans_ger.xml");
    write_file(
        &cache,
        "1010017->Moderate;Colony01\n\
         1010343->Arctic;Africa\n\
         102->Moderate\n\
         0->Moderate\n\
         bad line without arrow\n",
    );
    let editor_files = app.join("EditorFiles");
    let t_all = editor_files.join("_tAll");
    let wrapper = t_all.join("1010017 [Kartoffel].xml");
    let mod_wrapper = t_all.join("1010017 [Kartoffel_MOD].xml");
    write_file(&wrapper, "<ModOps/>");
    write_file(&mod_wrapper, "<ModOps/>");
    write_file(
        &gui_file,
        "<Translations>\
         <Item><gui>Moderate</gui><trans>Alte Welt</trans></Item>\
         <Item><gui>Colony01</gui><trans>Neue Welt</trans></Item>\
         <Item><gui>Arctic</gui><trans>Arktis</trans></Item>\
         <Item><gui>Africa</gui><trans>Enbesa</trans></Item>\
         </Translations>",
    );

    let output = run_ok(&[
        "features",
        "regions-show",
        "1010017",
        "1010343",
        "102",
        "missing",
        "--app-dir",
        s(&app),
        "--lang",
        "ger",
        "--json",
    ]);
    let report = json_stdout(&output);
    assert_eq!(report["cache"].as_str().unwrap(), s(&cache));
    assert_eq!(report["entries"], 4);
    assert_eq!(report["editor_files"], Value::Null);
    assert_eq!(report["t_all"].as_str().unwrap(), s(&t_all));
    assert_eq!(report["gui_trans"].as_str().unwrap(), s(&gui_file));
    assert_eq!(report["translations_loaded"], true);
    assert_eq!(report["prefer_mods"], false);
    assert_eq!(report["count"], 4);
    let results = report["results"].as_array().unwrap();

    assert_eq!(results[0]["query"], "1010017");
    assert_eq!(results[0]["found"], true);
    assert_eq!(results[0]["raw"], "Moderate;Colony01");
    assert_eq!(results[0]["translated"], "Alte Welt, Neue Welt");
    assert_eq!(
        results[0]["regions"],
        serde_json::json!(["Moderate", "Colony01"])
    );
    assert_eq!(results[0]["region_number"], 2);

    assert_eq!(results[1]["query"], "1010343");
    assert_eq!(results[1]["raw"], "Arctic;Africa");
    assert_eq!(results[1]["translated"], "Arktis, Enbesa");
    assert_eq!(
        results[1]["regions"],
        serde_json::json!(["Arctic", "Africa"])
    );
    assert_eq!(results[1]["region_number"], 4);

    assert_eq!(results[2]["query"], "102");
    assert_eq!(results[2]["raw"], "Moderate");
    assert_eq!(results[2]["translated"], "Alte Welt");
    assert_eq!(results[2]["region_number"], 1);

    assert_eq!(results[3]["query"], "missing");
    assert_eq!(results[3]["found"], false);
    assert_eq!(results[3]["raw"], "");
    assert_eq!(results[3]["translated"], "");
    assert_eq!(results[3]["regions"], serde_json::json!([]));
    assert_eq!(results[3]["region_number"], 0);

    // Without --lang/--gui-trans the translated form is the raw names joined
    // with ", ".
    let output = run_ok(&[
        "features",
        "regions-show",
        "1010017",
        "--app-dir",
        s(&app),
        "--json",
    ]);
    let report = json_stdout(&output);
    assert_eq!(report["translations_loaded"], false);
    assert_eq!(report["gui_trans"], Value::Null);
    assert_eq!(report["results"][0]["raw"], "Moderate;Colony01");
    assert_eq!(report["results"][0]["translated"], "Moderate, Colony01");
    assert_eq!(report["results"][0]["region_number"], 2);

    // Explicit --gui-trans works without --app-dir when --cache is given.
    let output = run_ok(&[
        "features",
        "regions-show",
        "1010343",
        "--cache",
        s(&cache),
        "--gui-trans",
        s(&gui_file),
        "--json",
    ]);
    let report = json_stdout(&output);
    assert_eq!(report["t_all"], Value::Null);
    assert_eq!(report["editor_files"], Value::Null);
    assert_eq!(report["translations_loaded"], true);
    assert_eq!(report["results"][0]["raw"], "Arctic;Africa");
    assert_eq!(report["results"][0]["translated"], "Arktis, Enbesa");
    assert_eq!(report["results"][0]["region_number"], 4);

    // Path-keyed cache: get_region resolves _tAll wrappers and prefer_mods
    // switches to the *_MOD].xml wrapper.
    let path_cache = scratch.path().join("path_regions.cache");
    write_file(
        &path_cache,
        format!(
            "{}->Moderate\n{}->Arctic\n",
            wrapper.display(),
            mod_wrapper.display()
        ),
    );
    let output = run_ok(&[
        "features",
        "regions-show",
        "1010017",
        "--cache",
        s(&path_cache),
        "--editor-files",
        s(&editor_files),
        "--json",
    ]);
    let report = json_stdout(&output);
    assert_eq!(report["editor_files"].as_str().unwrap(), s(&editor_files));
    assert_eq!(report["t_all"].as_str().unwrap(), s(&t_all));
    assert_eq!(report["results"][0]["raw"], "Moderate");
    assert_eq!(report["results"][0]["region_number"], 1);
    let output = run_ok(&[
        "features",
        "regions-show",
        "1010017",
        "--cache",
        s(&path_cache),
        "--editor-files",
        s(&editor_files),
        "--prefer-mods",
        "--json",
    ]);
    let report = json_stdout(&output);
    assert_eq!(report["prefer_mods"], true);
    assert_eq!(report["results"][0]["raw"], "Arctic");
    assert_eq!(report["results"][0]["region_number"], 3);

    // Text output.
    let output = run_ok(&[
        "features",
        "regions-show",
        "1010017",
        "--app-dir",
        s(&app),
        "--lang",
        "ger",
    ]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("regions-show: 4 entries in"), "{stdout}");
    assert!(stdout.contains("raw=\"Moderate;Colony01\""), "{stdout}");
    assert!(
        stdout.contains("translated=\"Alte Welt, Neue Welt\""),
        "{stdout}"
    );
    assert!(stdout.contains("region_number=2"), "{stdout}");

    // Edge/error inputs.
    assert!(
        run_err(&["features", "regions-show", "--app-dir", s(&app)])
            .contains("at least one GUID or name is required")
    );
    assert!(
        run_err(&["features", "regions-show", "   ", "--app-dir", s(&app)])
            .contains("at least one GUID or name is required")
    );
    let empty_app = scratch.path().join("empty_app");
    fs::create_dir_all(&empty_app).unwrap();
    assert!(
        run_err(&[
            "features",
            "regions-show",
            "1010017",
            "--app-dir",
            s(&empty_app),
        ])
        .contains("regions cache not found")
    );
    assert!(
        run_err(&["features", "regions-show", "1010017"])
            .contains("regions cache not found: provide --app-dir")
    );
    assert!(
        run_err(&[
            "features",
            "regions-show",
            "1010017",
            "--app-dir",
            s(&scratch.path().join("missing_app")),
        ])
        .contains("app folder not found")
    );
    assert!(
        run_err(&[
            "features",
            "regions-show",
            "1010017",
            "--cache",
            s(&cache),
            "--editor-files",
            s(&scratch.path().join("missing_editor_files")),
        ])
        .contains("EditorFiles folder not found")
    );
    assert!(
        run_err(&[
            "features",
            "regions-show",
            "1010017",
            "--cache",
            s(&cache),
            "--gui-trans",
            s(&scratch.path().join("missing_trans.xml")),
        ])
        .contains("GUI translations file not found")
    );
    assert!(
        run_err(&[
            "features",
            "regions-show",
            "1010017",
            "--cache",
            s(&cache),
            "--lang",
            "ger",
        ])
        .contains("--lang requires --app-dir")
    );
    assert!(
        run_err(&[
            "features",
            "regions-show",
            "1010017",
            "--app-dir",
            s(&app),
            "--lang",
            "bogus",
        ])
        .contains("invalid --lang")
    );
}

#[test]
fn pop_max_res_cli_handles_names_files_and_invalid_xml() {
    let scratch = cli_scratch_dir();
    let pop_dir = scratch.path().join("Population");
    let farmer_xml = "<ModOps><ModOp Type=\"merge\" GUID=\"1010343\"><ResidentMax>40</ResidentMax></ModOp></ModOps>";
    write_file(&pop_dir.join("1010343 [Bauernhaus].xml"), farmer_xml);
    write_file(
        &pop_dir.join("114436 [Hirtenhaus].xml"),
        "<ModOps><ModOp><ResidentMax>15</ResidentMax></ModOp></ModOps>",
    );
    write_file(&pop_dir.join("bad.xml"), "<ModOps><ModOp><ResidentMax>oops");
    write_file(
        &pop_dir.join("text.xml"),
        "<ModOps><ModOp><ResidentMax>abc</ResidentMax></ModOp></ModOps>",
    );
    write_file(
        &scratch.path().join("outside.xml"),
        "<ModOps><ModOp><ResidentMax>99</ResidentMax></ModOp></ModOps>",
    );

    let run_pop = |args: &[&str]| -> Value {
        let mut full = vec!["features", "pop-max-res", "--json"];
        full.extend_from_slice(args);
        json_stdout(&run_ok(&full))
    };

    // Tier name alias and numeric index use get_max_res_for_population.
    let report = run_pop(&["--population-dir", s(&pop_dir), "--population", "farmer"]);
    assert_eq!(report["source"], "population_dir");
    assert_eq!(report["population_dir"].as_str().unwrap(), s(&pop_dir));
    assert_eq!(report["population"], "farmer");
    assert_eq!(report["method"], "name");
    assert_eq!(report["index"], 0);
    assert_eq!(report["file"], "1010343 [Bauernhaus].xml");
    assert_eq!(
        report["path"].as_str().unwrap(),
        s(&pop_dir.join("1010343 [Bauernhaus].xml"))
    );
    assert_eq!(report["exists"], true);
    assert_eq!(report["resident_max"], 40);
    assert_eq!(report["resident_files"], 13);

    let report = run_pop(&["--population-dir", s(&pop_dir), "--population", "0"]);
    assert_eq!(report["method"], "index");
    assert_eq!(report["index"], 0);
    assert_eq!(report["file"], "1010343 [Bauernhaus].xml");
    assert_eq!(report["resident_max"], 40);

    // Resident file name matches case-insensitively and canonicalizes.
    let report = run_pop(&[
        "--population-dir",
        s(&pop_dir),
        "--population",
        "1010343 [bauernhaus].xml",
    ]);
    assert_eq!(report["method"], "name");
    assert_eq!(report["index"], 0);
    assert_eq!(report["file"], "1010343 [Bauernhaus].xml");
    assert_eq!(report["resident_max"], 40);

    let report = run_pop(&["--population-dir", s(&pop_dir), "--population", "herder"]);
    assert_eq!(report["index"], 10);
    assert_eq!(report["file"], "114436 [Hirtenhaus].xml");
    assert_eq!(report["resident_max"], 15);

    // Missing file for a known tier -> 0 (as backend returns).
    let report = run_pop(&[
        "--population-dir",
        s(&pop_dir),
        "--population",
        "Grand Hotel",
    ]);
    assert_eq!(report["index"], 12);
    assert_eq!(report["file"], "601445 [Grand Hotel].xml");
    assert_eq!(report["exists"], false);
    assert_eq!(report["resident_max"], 0);

    // Literal file names: invalid XML / non-numeric text / missing -> 0.
    for (name, exists) in [
        ("bad.xml", true),
        ("text.xml", true),
        ("missing.xml", false),
        ("../outside.xml", false),
        ("outside.xml", false),
    ] {
        let report = run_pop(&["--population-dir", s(&pop_dir), "--population", name]);
        assert_eq!(report["method"], "file", "{name}");
        assert_eq!(report["index"], Value::Null, "{name}");
        assert_eq!(report["file"], name, "{name}");
        assert_eq!(report["exists"], exists, "{name}");
        assert_eq!(report["resident_max"], 0, "{name}");
    }

    // Out-of-range index returns 0 with no resolved file.
    let report = run_pop(&["--population-dir", s(&pop_dir), "--population", "13"]);
    assert_eq!(report["method"], "index");
    assert_eq!(report["index"], 13);
    assert_eq!(report["file"], Value::Null);
    assert_eq!(report["path"], Value::Null);
    assert_eq!(report["exists"], false);
    assert_eq!(report["resident_max"], 0);

    // Missing population directory still returns 0 (backend read failure).
    let report = run_pop(&[
        "--population-dir",
        s(&scratch.path().join("missing_population")),
        "--population",
        "farmer",
    ]);
    assert_eq!(report["resident_max"], 0);
    assert_eq!(report["exists"], false);
    assert_eq!(report["index"], 0);

    // --xml evaluates an arbitrary file through get_max_res_xml.
    let farmer_path = pop_dir.join("1010343 [Bauernhaus].xml");
    let report = run_pop(&["--xml", s(&farmer_path)]);
    assert_eq!(report["source"], "xml_file");
    assert_eq!(report["method"], "xml");
    assert_eq!(report["xml_file"].as_str().unwrap(), s(&farmer_path));
    assert_eq!(report["exists"], true);
    assert_eq!(report["resident_max"], 40);
    assert_eq!(report["file"], Value::Null);
    assert_eq!(report["index"], Value::Null);
    let report = run_pop(&["--xml", s(&pop_dir.join("text.xml"))]);
    assert_eq!(report["resident_max"], 0);

    // Text output.
    let stdout = String::from_utf8_lossy(
        &run_ok(&[
            "features",
            "pop-max-res",
            "--population-dir",
            s(&pop_dir),
            "--population",
            "farmer",
        ])
        .stdout,
    )
    .into_owned();
    assert!(
        stdout.contains("pop-max-res: 40  (1010343 [Bauernhaus].xml, index 0)"),
        "{stdout}"
    );
    assert!(stdout.contains("(present)"), "{stdout}");
    let stdout = String::from_utf8_lossy(
        &run_ok(&[
            "features",
            "pop-max-res",
            "--population-dir",
            s(&pop_dir),
            "--population",
            "missing.xml",
        ])
        .stdout,
    )
    .into_owned();
    assert!(stdout.contains("pop-max-res: 0  (missing.xml)"), "{stdout}");
    assert!(stdout.contains("(missing or invalid)"), "{stdout}");
    let stdout = String::from_utf8_lossy(
        &run_ok(&["features", "pop-max-res", "--xml", s(&farmer_path)]).stdout,
    )
    .into_owned();
    assert!(
        stdout.contains(&format!(
            "pop-max-res: 40  (XML file {})",
            farmer_path.display()
        )),
        "{stdout}"
    );

    // Edge/error inputs.
    assert!(run_err(&["features", "pop-max-res"]).contains("--population-dir <dir> is required"));
    assert!(
        run_err(&["features", "pop-max-res", "--population-dir", s(&pop_dir)])
            .contains("--population <file-or-name> is required")
    );
    assert!(
        run_err(&[
            "features",
            "pop-max-res",
            "--xml",
            s(&farmer_path),
            "--population",
            "farmer",
        ])
        .contains("--xml cannot be combined")
    );
    assert!(
        run_err(&[
            "features",
            "pop-max-res",
            "--xml",
            s(&scratch.path().join("missing.xml")),
        ])
        .contains("population XML file not found")
    );
    assert!(
        run_err(&[
            "features",
            "pop-max-res",
            "--population-dir",
            s(&pop_dir),
            "--population",
            "   ",
        ])
        .contains("--population must not be empty")
    );
}

#[test]
fn mods_anno_cli_lists_sorted_mods_and_filters() {
    let scratch = cli_scratch_dir();
    let anno = scratch.path().join("Anno1800");
    let mods = anno.join("mods");
    write_file(&mods.join("ModB/modtool.tag"), "[ModTool]\nProduct\n");
    fs::create_dir_all(mods.join("modA")).unwrap();
    write_file(&mods.join("_ModC/modtool.tag"), "[ModTool]\nItem\n");
    fs::create_dir_all(mods.join("EmptyMod")).unwrap();
    write_file(&mods.join("CaseMod/MODTOOL.TAG"), "[ModTool]\nFarm\n");
    write_file(&mods.join("-disabled/modtool.tag"), "[ModTool]\nItem\n");
    write_file(&mods.join(".hidden/modtool.tag"), "[ModTool]\nItem\n");
    write_file(&mods.join("loose.txt"), "plain file entry");
    write_file(&mods.join("-disabled.txt"), "hidden by dash");
    write_file(&mods.join(".hidden.txt"), "hidden by dot");

    let expected_all =
        serde_json::json!(["_ModC", "CaseMod", "EmptyMod", "loose.txt", "modA", "ModB"]);
    let expected_tagged = serde_json::json!(["_ModC", "CaseMod", "ModB"]);
    let expected_untagged = serde_json::json!(["EmptyMod", "loose.txt", "modA"]);

    // Default filter is all (anno_mods): hidden/disabled entries are skipped.
    let output = run_ok(&["features", "mods-anno", "--anno-dir", s(&anno), "--json"]);
    let report = json_stdout(&output);
    assert_eq!(report["anno_dir"].as_str().unwrap(), s(&anno));
    assert_eq!(report["mods_dir"].as_str().unwrap(), s(&mods));
    assert_eq!(report["mods_dir_exists"], true);
    assert_eq!(report["filter"], "all");
    assert_eq!(report["filter_type"], 0);
    assert_eq!(report["count"], 6);
    assert_eq!(report["mods"], expected_all);

    let output = run_ok(&[
        "features",
        "mods-anno",
        "--anno-dir",
        s(&anno),
        "--filter",
        "tagged",
        "--json",
    ]);
    let report = json_stdout(&output);
    assert_eq!(report["filter"], "tagged");
    assert_eq!(report["filter_type"], 1);
    assert_eq!(report["count"], 3);
    assert_eq!(report["mods"], expected_tagged);

    let output = run_ok(&[
        "features",
        "mods-anno",
        "--anno-dir",
        s(&anno),
        "--filter",
        "untagged",
        "--json",
    ]);
    let report = json_stdout(&output);
    assert_eq!(report["filter"], "untagged");
    assert_eq!(report["filter_type"], 2);
    assert_eq!(report["count"], 3);
    assert_eq!(report["mods"], expected_untagged);

    // Filter names are case-insensitive.
    let output = run_ok(&[
        "features",
        "mods-anno",
        "--anno-dir",
        s(&anno),
        "--filter",
        "TAGGED",
        "--json",
    ]);
    let report = json_stdout(&output);
    assert_eq!(report["filter"], "tagged");
    assert_eq!(report["mods"], expected_tagged);

    // Text output lists sorted names.
    let output = run_ok(&["features", "mods-anno", "--anno-dir", s(&anno)]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains(&format!(
            "mods-anno: 6 mod(s) in {} (filter all)",
            mods.display()
        )),
        "{stdout}"
    );
    assert!(stdout.contains("  _ModC"), "{stdout}");
    assert!(stdout.contains("  ModB"), "{stdout}");

    // Existing anno folder without a mods directory: empty list, no error.
    let no_mods = scratch.path().join("NoMods");
    fs::create_dir_all(&no_mods).unwrap();
    let output = run_ok(&["features", "mods-anno", "--anno-dir", s(&no_mods), "--json"]);
    let report = json_stdout(&output);
    assert_eq!(report["mods_dir_exists"], false);
    assert_eq!(report["count"], 0);
    assert_eq!(report["mods"], serde_json::json!([]));
    let output = run_ok(&["features", "mods-anno", "--anno-dir", s(&no_mods)]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("mods folder missing"), "{stdout}");

    // Edge/error inputs.
    assert!(
        run_err(&[
            "features",
            "mods-anno",
            "--anno-dir",
            s(&scratch.path().join("missing_anno")),
        ])
        .contains("Anno folder is not a directory")
    );
    assert!(
        run_err(&[
            "features",
            "mods-anno",
            "--anno-dir",
            s(&anno),
            "--filter",
            "weird",
        ])
        .contains("unknown --filter")
    );
}
