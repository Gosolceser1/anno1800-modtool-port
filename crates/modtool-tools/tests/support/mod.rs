//! Shared synthetic fixtures for the modtool-tools integration tests.
//!
//! Everything here is synthetic test data; no original ModTool binary is run.
//! Real-data tests locate the current retail extraction under
//! `target/retail-live` / `target/retail-current` and skip when it is absent.

#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};

use tempfile::TempDir;

use modtool_tools::assetfix::{AssetFix, AssetFixLayout};

pub const TEMPLATES_XML: &str = r#"<?xml version="1.0" encoding="utf-8"?>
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
          <Cost>
            <Costs>
              <Item>
                <Amount>100</Amount>
              </Item>
            </Costs>
          </Cost>
        </Building>
        <Foo>
          <Bar>template-bar</Bar>
          <Empty />
        </Foo>
        <OnlyTemplate>from-template</OnlyTemplate>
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

pub const PROPERTIES_XML: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<Properties>
  <Groups>
    <Group>
      <DefaultValues>
        <Standard>
          <Comments />
          <InfoDescription>0</InfoDescription>
          <Version>main</Version>
          <BuildNumber>99</BuildNumber>
        </Standard>
        <Foo>
          <Bar>bar-default</Bar>
          <Extra>extra-default</Extra>
        </Foo>
        <TextPool>
          <Text>0</Text>
        </TextPool>
      </DefaultValues>
      <Name>Default</Name>
    </Group>
  </Groups>
</Properties>
"#;

pub const TEXTS_XML: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<TextExport>
  <Texts>
    <Text><GUID>2001</GUID><Text>Product One</Text></Text>
    <Text><GUID>2002</GUID><Text>Farm Two</Text></Text>
    <Text><GUID>2003</GUID><Text>Item Three</Text></Text>
    <Text><GUID>900001</GUID><Text>Hello -- World!</Text></Text>
    <Text><GUID>900002</GUID><Text>abc</Text></Text>
    <Text><GUID>900003</GUID><Text>abcd</Text></Text>
    <Text><GUID>900004</GUID><Text>----</Text></Text>
  </Texts>
</TextExport>
"#;

/// Partial asset in the shape AssetFix expects (`<ModOps><ModOp><Asset>`).
pub const PARTIAL_GUILDHOUSE: &str = r#"<ModOps><ModOp GUID="1001" Type="Replace" Path="/"><Asset><Template>Guildhouse</Template><Values><Standard><GUID>1001</GUID><Name>guild_origin</Name><InfoDescription>900001</InfoDescription><Version>custom</Version></Standard><Building><AssociatedRegions>Colony01</AssociatedRegions><Cost><Costs><Item><Amount>42</Amount><VectorElement>v1</VectorElement></Item><Item><Amount>43</Amount><VectorElement>v2</VectorElement></Item></Costs></Cost></Building><Foo><Bar attr="drop-me">original-bar</Bar></Foo></Values></Asset></ModOp></ModOps>"#;

/// Base asset used by the BaseAssetGUID dependency-fix test. Its template is
/// deliberately not in `fixlist`; C# still accepted the asset because the base
/// merge wrote the target before formatting.
pub const BASE_NON_FIXLIST: &str = r#"<ModOps><ModOp GUID="1001" Type="Replace" Path="/"><Asset><Template>NotInFixlistBase</Template><Values><Standard><GUID>1001</GUID><Name>base_name</Name><InfoDescription>900002</InfoDescription></Standard><Foo><Bar>base-bar</Bar><Keep>base-keep</Keep></Foo></Values></Asset></ModOp></ModOps>"#;

/// Partial asset that derives from [`BASE_NON_FIXLIST`].
pub const PARTIAL_DERIVED: &str = r#"<ModOps><ModOp GUID="2002" Type="Replace" Path="/"><Asset><BaseAssetGUID>1001</BaseAssetGUID><Template>NotInFixlistBase</Template><Values><Standard><GUID>2002</GUID><Name>derived_name</Name><InfoDescription>900003</InfoDescription></Standard><Foo><Bar>derived-bar</Bar></Foo></Values></Asset></ModOp></ModOps>"#;

/// Asset with a template that is neither in fixlist nor derivable.
pub const PARTIAL_UNKNOWN: &str = r#"<ModOps><ModOp GUID="3003" Type="Replace" Path="/"><Asset><Template>UnknownTemplate</Template><Values><Standard><GUID>3003</GUID><Name>unknown</Name></Standard></Values></Asset></ModOp></ModOps>"#;

/// World-map fixture used by AssetFix and WatchDog spline tests. It is a
/// valid single-root XML document (the real C# code loads it with
/// `XmlDocument.Load`), with the same element names as the bundled
/// `world_map_01.ok` snapshot.
pub const WORLD_MAP_XML: &str = r#"<DummyRoot>
  <IdCounter>100</IdCounter>
  <Groups>
    <i>
      <Name>180023</Name>
      <Id>95</Id>
      <Position><x>1.000000</x><y>-0.181641</y><z>2.000000</z></Position>
      <Dummies>
        <i>
          <Name>180023_0</Name>
          <Id>96</Id>
          <Position><x>1.500000</x><y>-0.181641</y><z>2.500000</z></Position>
        </i>
      </Dummies>
    </i>
    <i>
      <Name>180025</Name>
      <Id>92</Id>
      <Position><x>3.000000</x><y>-0.181641</y><z>4.000000</z></Position>
      <Dummies />
    </i>
  </Groups>
  <SplineData>
    <k>180023_180025</k>
    <v>
      <Name>180023_180025</Name>
      <Id>50</Id>
      <ControlPoints>
        <i><x>1.000000</x><y>-0.181641</y><z>2.000000</z></i>
        <i><x>3.000000</x><y>-0.181641</y><z>4.000000</z></i>
      </ControlPoints>
      <ApproximationPoints>
        <i><x>1.000000</x><y>-0.181641</y><z>2.000000</z></i>
      </ApproximationPoints>
    </v>
    <k>110934_103943</k>
    <v>
      <Name>110934_103943</Name>
      <Id>51</Id>
      <ControlPoints>
        <i><x>5.000000</x><y>-0.181641</y><z>6.000000</z></i>
      </ControlPoints>
      <ApproximationPoints>
        <i><x>5.000000</x><y>-0.181641</y><z>6.000000</z></i>
      </ApproximationPoints>
    </v>
    <k>103943_110934</k>
    <v>
      <Name>103943_110934</Name>
      <Id>52</Id>
      <ControlPoints>
        <i><x>7.000000</x><y>-0.181641</y><z>8.000000</z></i>
      </ControlPoints>
      <ApproximationPoints>
        <i><x>7.000000</x><y>-0.181641</y><z>8.000000</z></i>
      </ApproximationPoints>
    </v>
    <k>180025_180023</k>
    <v>
      <Name>180025_180023</Name>
      <Id>53</Id>
      <ControlPoints>
        <i><x>9.000000</x><y>-0.181641</y><z>10.000000</z></i>
      </ControlPoints>
      <ApproximationPoints>
        <i><x>9.000000</x><y>-0.181641</y><z>10.000000</z></i>
      </ApproximationPoints>
    </v>
  </SplineData>
</DummyRoot>
"#;

/// Collection used by WatchDog tests. Document order matters for results.
pub const WATCHDOG_COLLECTION: &str = r#"<ModOps>
  <ModOp GUID="2001" Type="Replace" Path="/">
    <Asset>
      <Template>Product</Template>
      <Values>
        <Standard><GUID>2001</GUID><Name>Product One</Name><InfoDescription>900001</InfoDescription></Standard>
        <Flag>1</Flag>
        <StackLimit>10</StackLimit>
        <StackLimit>abc</StackLimit>
        <Tags>Alpha,Beta</Tags>
        <Tags>alpha-again</Tags>
        <FactoryOutputs><Item><Product>1010017</Product></Item></FactoryOutputs>
        <FactoryInputs><Item><Product>1010001</Product></Item><Item><Product>1010002</Product></Item></FactoryInputs>
      </Values>
    </Asset>
  </ModOp>
  <ModOp GUID="2002" Type="Replace" Path="/">
    <Asset>
      <Template>FarmBuilding</Template>
      <Values>
        <Standard><GUID>2002</GUID><Name>Farm Two</Name></Standard>
        <Flag>0</Flag>
        <StackLimit>7</StackLimit>
        <Tags>alpha</Tags>
        <FactoryOutputs><Item><Product>1010018</Product></Item></FactoryOutputs>
      </Values>
    </Asset>
  </ModOp>
  <ModOp GUID="2003" Type="Replace" Path="/">
    <Asset>
      <Template>GuildhouseItem</Template>
      <Values>
        <Standard><GUID>2003</GUID><Name>Item Three</Name></Standard>
        <StackLimit>-1</StackLimit>
        <ItemEffect><EffectTargets><Item><GUID>10000</GUID></Item><Item><GUID>900100</GUID></Item></EffectTargets></ItemEffect>
      </Values>
    </Asset>
  </ModOp>
  <ModOp GUID="2004" Type="Replace" Path="/">
    <Asset>
      <Template>HarborOfficeItem</Template>
      <Values>
        <Standard><GUID>2004</GUID><Name>Item Four</Name></Standard>
        <ItemEffect><EffectTargets><Item><GUID>900100</GUID></Item></EffectTargets></ItemEffect>
      </Values>
    </Asset>
  </ModOp>
  <ModOp GUID="2005" Type="Replace" Path="/">
    <Asset>
      <Template>Product</Template>
      <Values>
        <Standard><GUID>2005</GUID><Name>Product Five</Name></Standard>
        <Flag>notint</Flag>
        <StackLimit>abc</StackLimit>
        <ItemEffect><EffectTargets><Item><GUID>999999</GUID></Item><Item><GUID>900100</GUID></Item></EffectTargets></ItemEffect>
      </Values>
    </Asset>
  </ModOp>
  <ModOp GUID="3001" Type="Replace" Path="/">
    <Asset>
      <Template>FactoryBuilding7</Template>
      <Values>
        <Standard><GUID>3001</GUID><Name>Factory</Name></Standard>
        <FactoryOutputs><Item><Product>1010019</Product></Item></FactoryOutputs>
      </Values>
    </Asset>
  </ModOp>
  <ModOp GUID="4001" Type="Replace" Path="/">
    <Asset>
      <Template>TradeShip</Template>
      <Values>
        <Standard><GUID>4001</GUID><Name>Ship</Name></Standard>
      </Values>
    </Asset>
  </ModOp>
  <ModOp GUID="5001" Type="Replace" Path="/">
    <Asset>
      <Template>PowerplantBuilding</Template>
      <Values>
        <Standard><GUID>5001</GUID><Name>Powerplant</Name></Standard>
      </Values>
    </Asset>
  </ModOp>
  <ModOp GUID="6001" Type="Replace" Path="/">
    <Asset>
      <Template>Skin</Template>
      <Values>
        <Standard><GUID>6001</GUID><Name>Skin</Name></Standard>
      </Values>
    </Asset>
  </ModOp>
  <ModOp GUID="7001" Type="Replace" Path="/">
    <Asset>
      <Template>Guildhouse</Template>
      <Values>
        <Standard><GUID>7001</GUID><Name>Guildhouse</Name></Standard>
      </Values>
    </Asset>
  </ModOp>
</ModOps>
"#;

/// A `_tAll` file containing two ModOps. WatchDog `CreateCollection` imports
/// both (the C# `SelectSingleNode("//ModOp")` dropped the second; fixed).
pub const T_ALL_TWO_MODS: &str = r#"<ModOps><ModOp GUID="8001" Type="Replace" Path="/"><Asset><Template>Product</Template><Values><Standard><GUID>8001</GUID><Name>First</Name></Standard></Values></Asset></ModOp><ModOp GUID="8002" Type="Replace" Path="/"><Asset><Template>Product</Template><Values><Standard><GUID>8002</GUID><Name>Second</Name></Standard></Values></Asset></ModOp></ModOps>"#;

pub const T_ALL_ONE_MOD: &str = r#"<ModOps><ModOp GUID="8003" Type="Replace" Path="/"><Asset><Template>Product</Template><Values><Standard><GUID>8003</GUID><Name>Third</Name></Standard></Values></Asset></ModOp></ModOps>"#;

/// Effects file used by `FindByTarget` / `find_items_by_target`: effect 900100
/// targets building 10000.
pub const EFFECT_BOOST: &str = r#"<ModOps><ModOp GUID="900100" Type="Replace" Path="/"><Asset><Template>ItemEffectTargetPool</Template><Values><Standard><GUID>900100</GUID><Name>Boost</Name></Standard><EffectTargetGUIDs><Item><GUID>10000</GUID></Item></EffectTargetGUIDs></Values></Asset></ModOp></ModOps>"#;

pub const EFFECT_BOOST_TWO: &str = r#"<ModOps><ModOp GUID="900200" Type="Replace" Path="/"><Asset><Template>ItemEffectTargetPool</Template><Values><Standard><GUID>900200</GUID><Name>Boost2</Name></Standard><EffectTargetGUIDs><Item><GUID>10000</GUID></Item></EffectTargetGUIDs></Values></Asset></ModOp></ModOps>"#;

pub const TRADE_CONTRACT: &str = r#"<ModOps><ModOp GUID="131764" Type="Replace" Path="/"><Asset><Template>TradeContractFeature</Template><Values><Standard><GUID>131764</GUID><Name>Trader Contract</Name></Standard><Traders><Item><TraderName>B</TraderName><Id>2</Id></Item><Item><TraderName>A</TraderName><Id>1</Id></Item><Item><TraderName>C</TraderName><Id>3</Id></Item></Traders></Values></Asset></ModOp></ModOps>"#;

pub struct Workspace {
    pub temp: TempDir,
}

impl Workspace {
    pub fn new() -> Self {
        Self {
            temp: tempfile::tempdir().expect("tempdir"),
        }
    }

    pub fn root(&self) -> &Path {
        self.temp.path()
    }

    pub fn path(&self, relative: &str) -> PathBuf {
        self.root().join(relative)
    }

    pub fn write(&self, relative: &str, content: &str) -> PathBuf {
        let path = self.path(relative);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("create parent");
        }
        fs::write(&path, content).expect("write fixture");
        path
    }

    pub fn write_bytes(&self, relative: &str, bytes: &[u8]) -> PathBuf {
        let path = self.path(relative);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("create parent");
        }
        fs::write(&path, bytes).expect("write fixture bytes");
        path
    }

    pub fn read(&self, relative: &str) -> String {
        fs::read_to_string(self.path(relative)).expect("read fixture")
    }

    pub fn read_bytes(&self, relative: &str) -> Vec<u8> {
        fs::read(self.path(relative)).expect("read fixture bytes")
    }

    pub fn exists(&self, relative: &str) -> bool {
        self.path(relative).exists()
    }

    pub fn dir(&self, relative: &str) -> PathBuf {
        let path = self.path(relative);
        fs::create_dir_all(&path).expect("create dir");
        path
    }
}

/// Build a complete AssetFix test workspace with source XML, resources,
/// editor files, bin outputs and a valid world map under `<root>/mods`.
pub fn assetfix_workspace() -> (Workspace, AssetFix) {
    let workspace = Workspace::new();
    workspace.write("source_xml/templates.xml", TEMPLATES_XML);
    workspace.write("source_xml/properties.xml", PROPERTIES_XML);
    workspace.write("source_xml/texts_english.xml", TEXTS_XML);
    workspace.write("source_xml/texts_german.xml", TEXTS_XML);
    workspace.write(
        "res/used_templates.txt",
        "Product\nGuildhouse\nNotInFixlistBase\n",
    );
    workspace.dir("EditorFiles/_tAll");
    workspace.dir("bin");
    workspace.write(
        "mods/[Sessions] ModTool/data/graphics/ui/3d_objects/world_map/world_map_01.xml",
        WORLD_MAP_XML,
    );
    let root = workspace.root().to_path_buf();
    let anno_mods = root.join("mods");
    let layout = AssetFixLayout::from_modtool_root(&root, &anno_mods);
    let engine = AssetFix::new(layout);
    (workspace, engine)
}

/// Build a WatchDog test workspace with synthetic collection/texts and the
/// WatchDog world-map location (`[Map] 000`).
pub fn watchdog_workspace() -> (Workspace, modtool_tools::watchdog::WatchDogLayout) {
    let workspace = Workspace::new();
    workspace.write("source_xml/texts_english.xml", TEXTS_XML);
    workspace.write("source_xml/texts_german.xml", TEXTS_XML);
    workspace.write("bin/collection.xml", WATCHDOG_COLLECTION);
    workspace.dir("EditorFiles/_tAll");
    workspace.dir("EditorFiles/_lEffects");
    workspace.dir("bin");
    workspace.dir("new_mods");
    workspace.dir("Temp/Docklands");
    workspace.write(
        "mods/[Map] 000/data/graphics/ui/3d_objects/world_map/world_map_01.xml",
        WORLD_MAP_XML,
    );
    let root = workspace.root().to_path_buf();
    let anno_mods = root.join("mods");
    let layout = modtool_tools::watchdog::WatchDogLayout::from_modtool_root(&root, &anno_mods);
    (workspace, layout)
}

/// Locate the current retail asset XML directory (`target/retail-live` or
/// `target/retail-current`), or `None` when the extraction is absent.
pub fn retail_asset_dir() -> Option<PathBuf> {
    let candidates = [
        PathBuf::from("../../target/retail-live/data/config/export/main/asset"),
        PathBuf::from("target/retail-live/data/config/export/main/asset"),
        PathBuf::from("../../target/retail-current/data33/data/config/export/main/asset"),
        PathBuf::from("target/retail-current/data33/data/config/export/main/asset"),
    ];
    candidates.into_iter().find(|candidate| {
        candidate.join("templates.xml").is_file() && candidate.join("properties.xml").is_file()
    })
}

/// Locate `texts_german.xml` in the current retail extraction.
pub fn retail_texts_path(language: &str) -> Option<PathBuf> {
    let candidates = [
        PathBuf::from(format!(
            "../../target/retail-live/data/config/gui/texts_{language}.xml"
        )),
        PathBuf::from(format!(
            "target/retail-live/data/config/gui/texts_{language}.xml"
        )),
        PathBuf::from(format!(
            "../../target/retail-current/data33/data/config/gui/texts_{language}.xml"
        )),
        PathBuf::from(format!(
            "target/retail-current/data33/data/config/gui/texts_{language}.xml"
        )),
    ];
    candidates.into_iter().find(|path| path.is_file())
}

/// Locate a real scenario `assets.xml` (a small but genuine Anno asset file)
/// for WatchDog parsing/XPath tests.
pub fn retail_scenario_assets() -> Option<PathBuf> {
    let candidates = [
        PathBuf::from(
            "../../target/retail-current/data31/data/dlc11/scenario03/config/game/assets/scenario/config/export/main/asset/assets.xml",
        ),
        PathBuf::from(
            "target/retail-current/data31/data/dlc11/scenario03/config/game/assets/scenario/config/export/main/asset/assets.xml",
        ),
        PathBuf::from(
            "../../target/retail-current/data33/data/dlc10/scenario02/config/game/assets/scenario/config/export/main/asset/assets.xml",
        ),
        PathBuf::from(
            "target/retail-current/data33/data/dlc10/scenario02/config/game/assets/scenario/config/export/main/asset/assets.xml",
        ),
    ];
    candidates.into_iter().find(|path| path.is_file())
}

/// Collect relative paths of all files beneath `dir`, sorted, using `/`.
pub fn relative_files(dir: &Path) -> Vec<String> {
    fn walk(root: &Path, current: &Path, out: &mut Vec<String>) {
        let Ok(entries) = fs::read_dir(current) else {
            return;
        };
        let mut entries: Vec<_> = entries.flatten().collect();
        entries.sort_by_key(|entry| entry.file_name());
        for entry in entries {
            let path = entry.path();
            if path.is_dir() {
                walk(root, &path, out);
            } else if let Ok(relative) = path.strip_prefix(root) {
                out.push(relative.to_string_lossy().replace('\\', "/"));
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, dir, &mut out);
    out
}

/// Assert a Windows-style `WD.result`-style CRLF file's lines.
pub fn crlf_lines(lines: &[&str]) -> Vec<u8> {
    let mut bytes = Vec::new();
    for line in lines {
        bytes.extend_from_slice(line.as_bytes());
        bytes.extend_from_slice(b"\r\n");
    }
    bytes
}
