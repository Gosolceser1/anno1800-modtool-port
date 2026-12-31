//! Tests for the direct Rust port of `AssetSplit.exe` (`legacy_split`).
//!
//! Synthetic fixtures exercise every C# branch described in
//! `_research/extracted/ilspy/AssetSplit/AssetSplit.decompiled.cs`; the
//! real-data test at the bottom uses the current retail extraction when it is
//! present and skips gracefully otherwise. All tests are written in English.

mod constants;
mod fixfile;
mod format;
mod graceful;
mod guard;
mod modtool;
mod options;
mod safety;
mod selection;
mod war_airship;

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use modtool_anno::legacy_split::{
    BUNDLED_USED_TEMPLATES, COST_GUIDS_AFRICA, COST_GUIDS_DEFAULT, FIXLIST, LegacySplitError,
    LegacySplitOptions, LocalSource, ModToolTargets, OverwritePolicy, SourcePlan, TEMPLATES_USED,
    TemplateList, builtin_used_templates, bundled_used_templates, find_all_nodes, fix_file,
    format_document, make_file_name, modtool_folders_for_template, parse_legacy_args,
    plan_local_source, read_property_names, read_translator, run_legacy_split,
    sanitize_comment_text, serialize_legacy_document, validate_output_root,
};
use modtool_core::asset_xml::{Document, NodeId, NodeKind};
use tempfile::tempdir;

// ---------------------------------------------------------------------------
// Fixture data (all inputs below are synthetic)
// ---------------------------------------------------------------------------

const TEMPLATES_XML: &str = r#"<?xml version="1.0" encoding="utf-8"?>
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
      <Name>GuildhouseItem</Name>
      <Properties>
        <Standard>
          <Version>main</Version>
        </Standard>
        <Item>
          <Some>template-some</Some>
        </Item>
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
        <Cost>
          <Costs>
            <Item>
              <Amount>50</Amount>
            </Item>
          </Costs>
        </Cost>
      </Properties>
    </Template>
    <Template>
      <Name>SerializationSample</Name>
      <Properties>
        <Standard>
          <Version>main</Version>
        </Standard>
      </Properties>
    </Template>
  </Group>
</Templates>
"#;

const PROPERTIES_XML: &str = r#"<?xml version="1.0" encoding="utf-8"?>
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
        <Cost>
          <Costs>
            <Item>
              <Amount>0</Amount>
            </Item>
          </Costs>
        </Cost>
      </DefaultValues>
      <Name>Default</Name>
    </Group>
  </Groups>
</Properties>
"#;

const TEXTS_XML: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<TextExport>
  <Texts>
    <Text><GUID>1004</GUID><Text>Localized Building</Text></Text>
    <Text><GUID>900001</GUID><Text>Hello -- World!</Text></Text>
    <Text><GUID>900002</GUID><Text>abc</Text></Text>
    <Text><GUID>900003</GUID><Text>abcd</Text></Text>
  </Texts>
</TextExport>
"#;

const ASSETS_XML: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<AssetList>
  <Groups>
    <Group>
      <Name>TestAssets</Name>
      <Assets>
        <Asset>
          <Template>Guildhouse</Template>
          <Values>
            <Standard>
              <GUID>1001</GUID>
              <Name>guild_origin</Name>
              <InfoDescription>900001</InfoDescription>
              <Version>custom</Version>
            </Standard>
            <Building>
              <AssociatedRegions>Colony01</AssociatedRegions>
              <Cost>
                <Costs>
                  <Item>
                    <Amount>42</Amount>
                    <VectorElement>v1</VectorElement>
                  </Item>
                  <Item>
                    <Amount>43</Amount>
                    <VectorElement>v2</VectorElement>
                  </Item>
                </Costs>
              </Cost>
            </Building>
            <Foo>
              <Bar attr="drop-me">original-bar</Bar>
            </Foo>
          </Values>
        </Asset>
        <Asset>
          <Template>Guildhouse</Template>
          <Values>
            <Standard>
              <GUID>1002</GUID>
              <Name>Bad/Name:Test*</Name>
              <InfoDescription>900002</InfoDescription>
            </Standard>
          </Values>
        </Asset>
        <Asset>
          <Template>Guildhouse</Template>
          <Values>
            <Standard>
              <GUID>1003</GUID>
              <Name></Name>
              <InfoDescription>900003</InfoDescription>
            </Standard>
          </Values>
        </Asset>
        <Asset>
          <Template>Guildhouse</Template>
          <Values>
            <Standard>
              <GUID>1004</GUID>
              <Name>TranslatedName</Name>
            </Standard>
          </Values>
        </Asset>
        <Asset>
          <Template>Guildhouse</Template>
          <Values>
            <Standard>
              <GUID>1010</GUID>
              <Name>africa</Name>
            </Standard>
            <Building>
              <AssociatedRegions>Africa</AssociatedRegions>
              <Cost>
                <Costs>
                  <Item>
                    <Amount>1</Amount>
                    <VectorElement>a</VectorElement>
                  </Item>
                  <Item>
                    <Amount>2</Amount>
                    <VectorElement>b</VectorElement>
                  </Item>
                  <Item>
                    <Amount>3</Amount>
                    <Ingredient>999</Ingredient>
                    <VectorElement>c</VectorElement>
                  </Item>
                </Costs>
              </Cost>
            </Building>
          </Values>
        </Asset>
        <Asset>
          <Template>Guildhouse</Template>
          <Values>
            <Standard>
              <GUID>1020</GUID>
              <Name>default_cost</Name>
            </Standard>
            <Building>
              <Cost>
                <Costs>
                  <Item><Amount>1</Amount><VectorElement>1</VectorElement></Item>
                  <Item><Amount>2</Amount><VectorElement>2</VectorElement></Item>
                  <Item><Amount>3</Amount><VectorElement>3</VectorElement></Item>
                  <Item><Amount>4</Amount><VectorElement>4</VectorElement></Item>
                  <Item><Amount>5</Amount><VectorElement>5</VectorElement></Item>
                  <Item><Amount>6</Amount><VectorElement>6</VectorElement></Item>
                  <Item><Amount>7</Amount><VectorElement>7</VectorElement></Item>
                </Costs>
              </Cost>
            </Building>
          </Values>
        </Asset>
        <Asset>
          <BaseAssetGUID>1001</BaseAssetGUID>
          <Values>
            <Standard>
              <GUID>2002</GUID>
              <Name>derived</Name>
            </Standard>
            <Building>
              <AssociatedRegions>Africa</AssociatedRegions>
              <Cost>
                <Costs>
                  <Item>
                    <Amount>77</Amount>
                    <VectorElement>dv</VectorElement>
                  </Item>
                </Costs>
              </Cost>
            </Building>
            <Foo>
              <Bar>derived-bar</Bar>
            </Foo>
          </Values>
        </Asset>
        <Asset>
          <Template>GuildhouseItem</Template>
          <Values>
            <Standard>
              <GUID>4004</GUID>
              <Name>guild_item</Name>
            </Standard>
            <Item>
              <Some>asset-some</Some>
            </Item>
          </Values>
        </Asset>
        <Asset>
          <Template>Guild</Template>
          <Values>
            <Standard>
              <GUID>4005</GUID>
              <Name>guild_short</Name>
            </Standard>
          </Values>
        </Asset>
        <Asset>
          <Template>RewardPool</Template>
          <Values>
            <Standard><GUID>5001</GUID><Name>reward_pool</Name></Standard>
          </Values>
        </Asset>
        <Asset>
          <Template>ProductionChain</Template>
          <Values>
            <Standard><GUID>5002</GUID><Name>production_chain</Name></Standard>
          </Values>
        </Asset>
        <Asset>
          <Template>RewardItemPool</Template>
          <Values>
            <Standard><GUID>5003</GUID><Name>reward_item_pool</Name></Standard>
          </Values>
        </Asset>
        <Asset>
          <Template>ItemEffectTargetPool</Template>
          <Values>
            <Standard><GUID>5004</GUID><Name>effect_pool</Name></Standard>
            <Cost>
              <Costs>
                <Item>
                  <VectorElement>sibling-only</VectorElement>
                  <Amount>5</Amount>
                </Item>
              </Costs>
            </Cost>
          </Values>
        </Asset>
        <Asset>
          <Template>PopulationLevel7</Template>
          <Values>
            <Standard><GUID>5005</GUID><Name>population_level</Name></Standard>
          </Values>
        </Asset>
        <Asset>
          <Template>ResidenceBuilding7_Colony</Template>
          <Values>
            <Standard><GUID>5006</GUID><Name>residence_colony</Name></Standard>
          </Values>
        </Asset>
        <Asset>
          <Template>Region</Template>
          <Values>
            <Standard><GUID>5007</GUID><Name>region_asset</Name></Standard>
          </Values>
        </Asset>
        <Asset>
          <Template>Trigger</Template>
          <Values>
            <Standard><GUID>5008</GUID><Name>trigger_asset</Name></Standard>
          </Values>
        </Asset>
        <Asset>
          <Template>FeatureUnlock</Template>
          <Values>
            <Standard><GUID>5009</GUID><Name>feature_asset</Name></Standard>
          </Values>
        </Asset>
        <Asset>
          <Template>Product</Template>
          <Values>
            <Standard><GUID>5010</GUID><Name>product</Name></Standard>
            <Cost>
              <Costs>
                <Item>
                  <Amount>60</Amount>
                  <VectorElement>p</VectorElement>
                </Item>
              </Costs>
            </Cost>
          </Values>
        </Asset>
        <Asset>
          <Template>SerializationSample</Template>
          <Values>
            <Standard>
              <GUID>6006</GUID>
              <Name>ser</Name>
            </Standard>
            <Flags>
              <ExplicitEmpty></ExplicitEmpty>
              <SelfClosing />
              <Mixed>text <Bold>bold</Bold> tail</Mixed>
              <InlineComment>x<!-- note -->y</InlineComment>
              <Quoted attr='a&amp;b"c'>v</Quoted>
              <CData><![CDATA[cd <data>]]></CData>
              <Block><!-- kept --></Block>
            </Flags>
          </Values>
        </Asset>
        <Asset>
          <Template>ProductList</Template>
          <Values>
            <Standard><GUID>6007</GUID><Name>product_list</Name></Standard>
          </Values>
        </Asset>
        <Asset>
          <Template>DifficultyBalancing</Template>
          <Values>
            <Standard><GUID>6010</GUID><Name>difficulty</Name></Standard>
          </Values>
        </Asset>
        <Asset>
          <Template>NotInAnyList</Template>
          <Values>
            <Standard><GUID>6011</GUID><Name>unselected</Name></Standard>
          </Values>
        </Asset>
        <Asset>
          <Template>VectorOnly</Template>
          <Values>
            <Standard><GUID>6012</GUID><Name>vector_only</Name></Standard>
            <VectorContainer>
              <VectorElement>outside-item</VectorElement>
            </VectorContainer>
            <Cost>
              <Costs>
                <Item>
                  <VectorElement>inside-item</VectorElement>
                </Item>
              </Costs>
            </Cost>
          </Values>
        </Asset>
        <Asset>
          <Template>Evil/../../escape</Template>
          <Values>
            <Standard><GUID>6013</GUID><Name>evil</Name></Standard>
          </Values>
        </Asset>
        <Asset>
          <Template>CON</Template>
          <Values>
            <Standard><GUID>6014</GUID><Name>con_asset</Name></Standard>
          </Values>
        </Asset>
        <Asset>
          <Values>
            <Standard><GUID>7007</GUID><Name>template_less</Name></Standard>
          </Values>
        </Asset>
        <Asset>
          <Template>Guildhouse</Template>
          <Values>
            <Standard><Name>no_guid</Name></Standard>
          </Values>
        </Asset>
      </Assets>
    </Group>
  </Groups>
</AssetList>
"#;

struct Fixture {
    _temp: tempfile::TempDir,
    root: PathBuf,
    assets: PathBuf,
    templates: PathBuf,
    properties: PathBuf,
    texts: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let temp = tempdir().unwrap();
        let root = temp.path().join("src");
        fs::create_dir_all(&root).unwrap();
        let assets = root.join("assets.xml");
        let templates = root.join("templates.xml");
        let properties = root.join("properties.xml");
        let texts = root.join("texts_english.xml");
        fs::write(&assets, ASSETS_XML).unwrap();
        fs::write(&templates, TEMPLATES_XML).unwrap();
        fs::write(&properties, PROPERTIES_XML).unwrap();
        fs::write(&texts, TEXTS_XML).unwrap();
        Self {
            _temp: temp,
            root,
            assets,
            templates,
            properties,
            texts,
        }
    }

    fn source(&self) -> LocalSource {
        LocalSource {
            assets: self.assets.clone(),
            templates: self.templates.clone(),
            properties: self.properties.clone(),
            texts: Some(self.texts.clone()),
        }
    }

    fn out(&self) -> PathBuf {
        self._temp.path().join("out")
    }

    fn options(&self, templates: &[&str]) -> LegacySplitOptions {
        let mut options = LegacySplitOptions::new(self.source(), self.out());
        options.templates =
            TemplateList::Lines(templates.iter().map(|s| (*s).to_owned()).collect());
        options
    }
}

// ---------------------------------------------------------------------------
// Small DOM helpers for assertions
// ---------------------------------------------------------------------------

fn parse_path(path: &Path) -> Document {
    Document::parse_bytes(&fs::read(path).unwrap()).unwrap()
}

fn at(doc: &Document, start: NodeId, path: &[&str]) -> Option<NodeId> {
    let mut current = start;
    for segment in path {
        current = doc.child(current, segment)?;
    }
    Some(current)
}

fn text_at(doc: &Document, start: NodeId, path: &[&str]) -> Option<String> {
    at(doc, start, path)
        .and_then(|node| doc.text_content(node))
        .map(|text| text.into_owned())
}

fn element_names(doc: &Document, node: NodeId) -> Vec<String> {
    doc.child_elements(node)
        .filter_map(|child| doc.name(child).map(str::to_owned))
        .collect()
}

/// Returns `(ModOp, Values)` from a legacy `<ModOps><ModOp><Asset><Values>` file.
fn asset_values(doc: &Document) -> (NodeId, NodeId) {
    let root = doc.root_element().expect("ModOps root");
    let modop = doc.child(root, "ModOp").expect("ModOp");
    let asset = doc.child(modop, "Asset").expect("Asset");
    let values = doc.child(asset, "Values").expect("Values");
    (modop, values)
}

fn modop_guid(doc: &Document) -> String {
    let root = doc.root_element().expect("ModOps root");
    let modop = doc.child(root, "ModOp").expect("ModOp");
    doc.attr(modop, "GUID")
        .expect("GUID attribute")
        .into_owned()
}

fn has_descendant_named(doc: &Document, name: &str) -> bool {
    let root = doc.root_element().expect("root");
    doc.name(root) == Some(name)
        || doc
            .descendants(root)
            .any(|node| doc.name(node) == Some(name))
}

fn xml_files_in(dir: &Path) -> Vec<String> {
    if !dir.is_dir() {
        return Vec::new();
    }
    let mut names: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .filter_map(|entry| {
            let entry = entry.unwrap();
            if !entry.file_type().unwrap().is_file() {
                return None;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            name.to_ascii_lowercase().ends_with(".xml").then_some(name)
        })
        .collect();
    names.sort();
    names
}

fn sorted(mut values: Vec<String>) -> Vec<String> {
    values.sort();
    values
}

fn error_text(error: &LegacySplitError) -> String {
    error.to_string()
}
