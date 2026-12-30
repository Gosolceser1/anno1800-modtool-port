//! Shared synthetic fixtures for the modtool-tools integration tests.
//!
//! Everything here is synthetic test data; no original ModTool binary is run.
//! Real-data tests locate the current retail extraction under
//! `target/retail-live` / `target/retail-current` and skip when it is absent.

#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};

use tempfile::TempDir;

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
