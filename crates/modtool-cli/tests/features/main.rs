//! Integration tests for the `modtool features` command group (split-assets,
//! export-templates, mods-list, settings-show).
//! All inputs are synthetic temp fixtures; shipped files are only read.

mod costs;
mod guid;
mod inspect;
mod mods_anno;
mod mods_list;
mod regions;
mod settings_show;
mod split;
mod translation_create;
mod translation_refresh;
mod triggers;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::Value;
use tempfile::tempdir;

fn binary() -> &'static str {
    env!("CARGO_BIN_EXE_modtool")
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

fn cli_scratch_dir() -> tempfile::TempDir {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp/cli-features");
    fs::create_dir_all(&root).unwrap();
    tempfile::Builder::new()
        .prefix("features-test-")
        .tempdir_in(&root)
        .unwrap()
}
