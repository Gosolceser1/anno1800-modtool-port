//! Tests for the direct Rust port of `AssetSplit.exe` (`legacy_split`).
//!
//! Synthetic fixtures exercise every C# branch described in
//! `_research/extracted/ilspy/AssetSplit/AssetSplit.decompiled.cs`; the
//! real-data test at the bottom uses the current retail extraction when it is
//! present and skips gracefully otherwise. All tests are written in English.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use modtool_anno::legacy_split::{
    BUNDLED_USED_TEMPLATES, COST_GUIDS_AFRICA, COST_GUIDS_DEFAULT, FIXLIST, LegacySplitError,
    LegacySplitOptions, LocalSource, ModToolTargets, OverwritePolicy, SourcePlan, TEMPLATES_USED,
    TemplateList, builtin_used_templates, bundled_used_templates, find_all_nodes, fix_file,
    format_document, make_file_name, modtool_folders_for_template, parse_legacy_args,
    plan_local_source, read_property_names, read_translator, run_legacy_split,
    run_legacy_split_with_document, sanitize_comment_text, scan_template_selection,
    serialize_legacy_document, validate_output_root,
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

// ---------------------------------------------------------------------------
// Option parsing and source planning
// ---------------------------------------------------------------------------

#[test]
fn legacy_arguments_parse_flags_and_help() {
    // C# Main lines 227-274: first three args are positional, flags follow.
    let args: Vec<String> = [
        "C:/Games/Anno 1800",
        "out",
        "english",
        "-c",
        "-f",
        "-t",
        "-y",
        "-u:custom_templates.txt",
        "-g:101260",
        "ignored-unknown-flag",
    ]
    .iter()
    .map(|s| (*s).to_owned())
    .collect();
    let parsed = parse_legacy_args(&args).unwrap();
    assert_eq!(parsed.source_root, PathBuf::from("C:/Games/Anno 1800"));
    assert_eq!(parsed.out_dir, PathBuf::from("out"));
    assert_eq!(
        parsed.language,
        modtool_anno::legacy_split::Language::Named("english".to_owned())
    );
    assert!(
        parsed.comments
            && parsed.fix
            && parsed.template_folders
            && parsed.overwrite
            && !parsed.modtool
    );
    assert_eq!(
        parsed.templates,
        TemplateList::File(PathBuf::from("custom_templates.txt"))
    );
    assert_eq!(parsed.guid_only.as_deref(), Some("101260"));

    // Fixed C# defect: C# Main lines 253-269 made modtool mode ignore
    // `-u:file` and always read `..\res\used_templates.txt`. The port honors
    // an explicit custom list in both modes.
    let modtool_args: Vec<String> = ["src", "out", "english", "-m", "-u:custom_templates.txt"]
        .iter()
        .map(|s| (*s).to_owned())
        .collect();
    let parsed = parse_legacy_args(&modtool_args).unwrap();
    assert!(parsed.modtool);
    assert_eq!(
        parsed.templates,
        TemplateList::File(PathBuf::from("custom_templates.txt"))
    );

    // AutoIt passes a bare `-u`; that means the default list (C# searched for "-u:").
    let bare_u: Vec<String> = ["src", "out", "german", "-u", "-t", "-f", "-c"]
        .iter()
        .map(|s| (*s).to_owned())
        .collect();
    let parsed = parse_legacy_args(&bare_u).unwrap();
    assert_eq!(parsed.templates, TemplateList::Bundled);
    assert_eq!(
        parsed.language,
        modtool_anno::legacy_split::Language::Named("german".to_owned())
    );
    assert!(
        parsed.comments
            && parsed.fix
            && parsed.template_folders
            && !parsed.overwrite
            && !parsed.modtool
    );
    assert_eq!(parsed.guid_only, None);

    // `-g:` with nothing after it behaves like no -g (C# checks Length > 0).
    let empty_g: Vec<String> = ["src", "out", "english", "-g:"]
        .iter()
        .map(|s| (*s).to_owned())
        .collect();
    assert_eq!(parse_legacy_args(&empty_g).unwrap().guid_only, None);

    // `-none` disables localization in this port (intentional fix of the C#
    // `texts_none.xml` bug); `none` is the legacy token.
    let none_args: Vec<String> = ["src", "out", "none", "-c"]
        .iter()
        .map(|s| (*s).to_owned())
        .collect();
    let parsed = parse_legacy_args(&none_args).unwrap();
    assert_eq!(parsed.language, modtool_anno::legacy_split::Language::None);
    assert_eq!(parsed.language.texts_path(Path::new("root")), None);

    // C# -h / fewer than three args exit 1 after printing help.
    let help: Vec<String> = ["-h"].iter().map(|s| (*s).to_owned()).collect();
    assert!(matches!(
        parse_legacy_args(&help),
        Err(LegacySplitError::Help(_))
    ));
    let short: Vec<String> = ["src", "out"].iter().map(|s| (*s).to_owned()).collect();
    assert!(matches!(
        parse_legacy_args(&short),
        Err(LegacySplitError::Help(_))
    ));
}

#[test]
fn source_planning_distinguishes_local_files_from_rda_install() {
    let fixture = Fixture::new();
    let language = modtool_anno::legacy_split::Language::Named("english".to_owned());
    let plan = plan_local_source(&fixture.root, &language);
    match plan {
        SourcePlan::Ready(source) => {
            assert_eq!(source.assets, fixture.assets);
            assert_eq!(source.templates, fixture.templates);
            assert_eq!(source.properties, fixture.properties);
            assert_eq!(source.texts.as_deref(), Some(fixture.texts.as_path()));
        }
        other => panic!("expected Ready, got {other:?}"),
    }

    // `Language::None` does not require (or load) a texts file.
    let none_plan = plan_local_source(&fixture.root, &modtool_anno::legacy_split::Language::None);
    match none_plan {
        SourcePlan::Ready(source) => assert!(source.texts.is_none()),
        other => panic!("expected Ready with no texts, got {other:?}"),
    }

    // Missing XML files in an existing folder -> the caller should run the
    // RDA extraction with the legacy filter first.
    fs::remove_file(&fixture.templates).unwrap();
    fs::remove_file(&fixture.texts).unwrap();
    match plan_local_source(&fixture.root, &language) {
        SourcePlan::NeedsRdaExtract {
            root,
            missing,
            filter,
        } => {
            assert_eq!(root, fixture.root);
            assert!(missing.contains(&"templates.xml".to_owned()), "{missing:?}");
            assert!(
                missing.contains(&"texts_english.xml".to_owned()),
                "{missing:?}"
            );
            assert!(filter.contains("data/config/export/main/asset/assets.xml"));
            assert!(filter.ends_with("data/config/gui/texts_"));
        }
        other => panic!("expected NeedsRdaExtract, got {other:?}"),
    }

    // A non-folder source produces Ready and fails later with MissingSource.
    let missing_root = fixture.root.join("does-not-exist");
    assert!(matches!(
        plan_local_source(&missing_root, &language),
        SourcePlan::Ready(_)
    ));

    // from_legacy_args reports the RDA step instead of guessing file names.
    let args: Vec<String> = [
        fixture.root.to_string_lossy().into_owned(),
        fixture
            ._temp
            .path()
            .join("out2")
            .to_string_lossy()
            .into_owned(),
        "english".to_owned(),
    ]
    .to_vec();
    match LegacySplitOptions::from_legacy_args(&args, None) {
        Err(LegacySplitError::RdaExtractionRequired { missing, .. }) => {
            assert!(missing.contains(&"templates.xml".to_owned()));
        }
        other => panic!("expected RdaExtractionRequired, got {other:?}"),
    }
}

#[test]
fn modtool_mode_requires_explicit_targets() {
    let fixture = Fixture::new();
    let args: Vec<String> = [
        fixture.root.to_string_lossy().into_owned(),
        fixture.out().to_string_lossy().into_owned(),
        "english".to_owned(),
        "-m".to_owned(),
    ]
    .to_vec();
    match LegacySplitOptions::from_legacy_args(&args, None) {
        Err(LegacySplitError::ModToolTargetsRequired) => {}
        other => panic!("expected ModToolTargetsRequired, got {other:?}"),
    }
    let targets = ModToolTargets {
        sibling_root: fixture._temp.path().join("EditorFiles"),
        collection_path: fixture._temp.path().join("bin/collection.xml"),
    };
    let options = LegacySplitOptions::from_legacy_args(&args, Some(targets.clone())).unwrap();
    assert_eq!(options.modtool, Some(targets));
    assert!(options.templates == TemplateList::Bundled);
    // Local source resolution found the four fixture files.
    assert_eq!(
        options.source.texts.as_deref(),
        Some(fixture.texts.as_path())
    );
}

// ---------------------------------------------------------------------------
// Embedded constants and lists
// ---------------------------------------------------------------------------

#[test]
fn bundled_and_builtin_template_lists_match_shipped_resources() {
    // The 67-entry fixlist (C# lines 140-149).
    assert_eq!(FIXLIST.len(), 67);
    assert!(FIXLIST.contains(&"Guildhouse"));
    assert!(FIXLIST.contains(&"FreeAreaBuilding"));
    assert!(FIXLIST.contains(&"VisitorPierColony"));
    assert!(!FIXLIST.contains(&"ResidenceBuilding7"));
    assert_eq!(
        FIXLIST.iter().filter(|name| **name == "Guildhouse").count(),
        1
    );

    // 131 built-in templates (C# lines 151-167), including the original
    // duplicate FeatureUnlock entry.
    assert_eq!(TEMPLATES_USED.len(), 131);
    let builtin = builtin_used_templates();
    assert_eq!(builtin.len(), 131);
    assert_eq!(builtin.first().map(String::as_str), Some("Skin"));
    assert_eq!(builtin.last().map(String::as_str), Some("FeatureUnlock"));
    assert_eq!(
        builtin
            .iter()
            .filter(|name| *name == "FeatureUnlock")
            .count(),
        2
    );
    assert!(builtin.contains(&"ResidenceBuilding7_Colony".to_owned()));

    // The bundled res/used_templates.txt has 139 lines including the literal
    // `[eof]` marker and entries that are not in the 131-entry array.
    assert_eq!(BUNDLED_USED_TEMPLATES.lines().count(), 139);
    let bundled = bundled_used_templates();
    assert_eq!(bundled.len(), 139);
    assert_eq!(
        bundled.first().map(String::as_str),
        Some("DifficultyBalancing")
    );
    assert_eq!(bundled.last().map(String::as_str), Some("[eof]"));
    assert!(bundled.contains(&"Trigger".to_owned()));
    assert!(bundled.contains(&"Profile_3rdParty".to_owned()));
    assert!(!builtin.contains(&"DifficultyBalancing".to_owned()));
    assert_eq!(TemplateList::Bundled.load().unwrap(), bundled);
    assert_eq!(TemplateList::Builtin.load().unwrap(), builtin);

    // Both cost tables (C# lines 832-833).
    assert_eq!(
        COST_GUIDS_AFRICA,
        [
            "1010017", "114356", "114402", "1010207", "1010218", "1010196"
        ]
    );
    assert_eq!(
        COST_GUIDS_DEFAULT,
        [
            "1010017", "1010196", "1010205", "1010218", "1010207", "1010202"
        ]
    );

    // xmlSaveToFolders mapping (C# lines 724-790).
    assert_eq!(
        modtool_folders_for_template("RewardPool"),
        vec!["RewardPool"]
    );
    assert_eq!(
        modtool_folders_for_template("ProductionChain"),
        vec!["ProductionChain"]
    );
    assert_eq!(
        modtool_folders_for_template("RewardItemPool"),
        vec!["RewardItemPool"]
    );
    assert_eq!(
        modtool_folders_for_template("ItemEffectTargetPool"),
        vec!["_lEffects"]
    );
    assert_eq!(
        modtool_folders_for_template("PopulationLevel7"),
        vec!["PopulationLevel7", "PopulationLevel7/org"]
    );
    assert_eq!(
        modtool_folders_for_template("ResidenceBuilding7_Colony"),
        vec!["_lResidents", "_lResidents/org"]
    );
    assert_eq!(
        modtool_folders_for_template("ResidenceBuilding-Unique"),
        vec!["_lResidents", "_lResidents/org"]
    );
    assert_eq!(
        modtool_folders_for_template("Region"),
        vec!["_lRegion", "_lRegion/org"]
    );
    assert_eq!(modtool_folders_for_template("Trigger"), vec!["Trigger"]);
    assert_eq!(
        modtool_folders_for_template("FeatureUnlock"),
        vec!["FeatureUnlock"]
    );
    assert!(modtool_folders_for_template("Product").is_empty());
    assert!(modtool_folders_for_template("Guildhouse").is_empty());
}

#[test]
fn read_properties_and_translator_use_csharp_inner_text() {
    let fixture = Fixture::new();
    let properties = parse_path(&fixture.properties);
    let names = read_property_names(&properties);
    // C# ReadProperties: every element whose InnerText equals "0"; the
    // indented source must be treated as if whitespace-only nodes were gone.
    for expected in [
        "InfoDescription",
        "Text",
        "TextPool",
        "Amount",
        "Item",
        "Costs",
        "Cost",
    ] {
        assert!(
            names.contains(expected),
            "missing property name {expected}: {names:?}"
        );
    }
    for unexpected in [
        "Version",
        "Standard",
        "Foo",
        "Name",
        "Comments",
        "BuildNumber",
    ] {
        assert!(
            !names.contains(unexpected),
            "unexpected property name {unexpected}"
        );
    }
    assert!(!names.contains("GUID"));
    assert!(!names.contains("Properties"));

    let texts = parse_path(&fixture.texts);
    let translator = read_translator(&texts);
    assert_eq!(translator.len(), 4);
    assert_eq!(
        translator.get("1004").map(String::as_str),
        Some("Localized Building")
    );
    assert_eq!(
        translator.get("900001").map(String::as_str),
        Some("Hello -- World!")
    );
    assert_eq!(translator.get("900002").map(String::as_str), Some("abc"));
    assert_eq!(translator.get("900003").map(String::as_str), Some("abcd"));
}

#[test]
fn custom_template_file_honors_bom_and_crlf_like_read_all_lines() {
    // C# `File.ReadAllLines` strips a UTF-8 BOM and splits CRLF/LF/CR lines.
    // Without BOM stripping the first entry would silently fail to match.
    let fixture = Fixture::new();
    let list_path = fixture._temp.path().join("custom_templates.txt");
    fs::write(&list_path, "\u{feff}Guildhouse\r\nProduct\r\n").unwrap();
    let mut options = fixture.options(&["ignored"]);
    options.templates = TemplateList::File(list_path);
    let summary = run_legacy_split(&options).unwrap();
    // Guildhouse assets (6 + GuildhouseItem + no_guid), Product, ProductList
    // and ProductionChain (which contains "Product"), plus the BaseAssetGUID
    // asset.
    assert_eq!(summary.assets_scanned, 28);
    assert_eq!(summary.assets_matched, 12);
    assert_eq!(summary.extracted_top_level, 10);
    assert_eq!(summary.extracted_base_asset, 1);
    let names = xml_files_in(&fixture.out());
    assert!(
        names.contains(&"1001 [guild_origin].xml".to_owned()),
        "{names:?}"
    );
    assert!(
        names.contains(&"5010 [product].xml".to_owned()),
        "{names:?}"
    );
    assert!(
        names.contains(&"5002 [production_chain].xml".to_owned()),
        "{names:?}"
    );
    assert!(
        names.contains(&"6007 [product_list].xml".to_owned()),
        "{names:?}"
    );
}

// ---------------------------------------------------------------------------
// Selection, naming, BaseAssetGUID flow
// ---------------------------------------------------------------------------

#[test]
fn substring_template_matching_selects_template_and_base_assets() {
    let fixture = Fixture::new();
    let options = fixture.options(&["Guildhouse"]);
    let summary = run_legacy_split(&options).unwrap();
    assert_eq!(summary.assets_scanned, 28);
    // Guildhouse assets (6), GuildhouseItem (substring, 1), the BaseAssetGUID
    // asset (selected because any list entry exists), and the GUID-less
    // Guildhouse asset which matches but writes nothing.
    assert_eq!(summary.assets_matched, 9);
    assert_eq!(summary.extracted_top_level, 7);
    assert_eq!(summary.extracted_base_asset, 1);
    assert_eq!(summary.merged_template_assets, 7);
    assert_eq!(summary.formatted_files, 7);
    assert_eq!(summary.fixed_dependencies, 0);
    assert!(
        summary
            .warnings
            .iter()
            .any(|w| w.contains("no Values/Standard/GUID")),
        "{:?}",
        summary.warnings
    );

    let out = fixture.out();
    assert_eq!(
        xml_files_in(&out),
        sorted(vec![
            "1001 [guild_origin].xml".to_owned(),
            "1002 [Bad_Name_Test_].xml".to_owned(),
            "1003 [1003].xml".to_owned(),
            "1004 [Localized Building].xml".to_owned(),
            "1010 [africa].xml".to_owned(),
            "1020 [default_cost].xml".to_owned(),
            "4004 [guild_item].xml".to_owned(),
        ])
    );
    assert_eq!(
        xml_files_in(&out.join("BaseAssetGUID")),
        vec!["2002 [derived].xml".to_owned()]
    );

    // `Guild` alone is not selected by "Guildhouse" (Contains direction:
    // Template.Contains(value), not value.Contains(Template)). `Guild` *does*
    // select both "Guild" and "Guildhouse"/"GuildhouseItem".
    let guild_only = Fixture::new();
    let mut options = guild_only.options(&["Guild"]);
    options.fix = false;
    let summary = run_legacy_split(&options).unwrap();
    assert_eq!(summary.assets_scanned, 28);
    assert_eq!(summary.assets_matched, 10);
    assert_eq!(summary.extracted_top_level, 8);
    assert_eq!(summary.extracted_base_asset, 1);
    let names = xml_files_in(&guild_only.out());
    assert!(
        names.contains(&"4005 [guild_short].xml".to_owned()),
        "{names:?}"
    );
    assert!(names.contains(&"4004 [guild_item].xml".to_owned()));
    assert_eq!(names.len(), 8);
}

#[test]
fn default_bundled_template_list_selects_difficulty_balancing_and_special_templates() {
    let fixture = Fixture::new();
    let assets = Document::parse_bytes(ASSETS_XML.as_bytes()).unwrap();
    let report = scan_template_selection(&assets, &bundled_used_templates());
    assert_eq!(report.assets_scanned, 28);
    assert_eq!(report.matched, 20);
    assert_eq!(report.matched_with_base_asset_guid, 1);
    assert_eq!(report.matched_without_guid, 1);
    assert_eq!(report.per_template.values().sum::<usize>(), report.matched);
    assert_eq!(report.per_template.get("DifficultyBalancing"), Some(&1));
    assert_eq!(report.per_template.get("ProductList"), Some(&1));
    assert_eq!(report.per_template.get(""), Some(&1));
    assert!(!report.per_template.contains_key("Guild"));
    assert!(!report.per_template.contains_key("SerializationSample"));

    // Builtin 131-entry array has no DifficultyBalancing entry.
    let builtin_report = scan_template_selection(&assets, &builtin_used_templates());
    assert_eq!(builtin_report.assets_scanned, 28);
    assert_eq!(builtin_report.matched, 19);
    assert!(
        !builtin_report
            .per_template
            .contains_key("DifficultyBalancing")
    );

    // Full run with TemplateList::default(): the BaseAssetGUID asset is
    // selected by every non-empty list, even though it has no Template.
    let mut options = LegacySplitOptions::new(fixture.source(), fixture.out());
    assert!(options.templates == TemplateList::Bundled);
    options.templates = TemplateList::default();
    let summary = run_legacy_split(&options).unwrap();
    assert_eq!(summary.assets_scanned, 28);
    assert_eq!(summary.assets_matched, 20);
    assert_eq!(summary.extracted_top_level, 18);
    assert_eq!(summary.extracted_base_asset, 1);
    let names = xml_files_in(&fixture.out());
    assert_eq!(names.len(), 18);
    for expected in [
        "6010 [difficulty].xml",
        "5001 [reward_pool].xml",
        "5004 [effect_pool].xml",
        "5006 [residence_colony].xml",
        "5008 [trigger_asset].xml",
        "5009 [feature_asset].xml",
        "6007 [product_list].xml",
    ] {
        assert!(
            names.contains(&expected.to_owned()),
            "missing {expected}: {names:?}"
        );
    }
    for missing in [
        "4005 [guild_short].xml",
        "5007 [region_asset].xml",
        "6006 [ser].xml",
        "6011 [unselected].xml",
        "7007 [template_less].xml",
    ] {
        assert!(!names.contains(&missing.to_owned()), "unexpected {missing}");
    }
    assert_eq!(
        xml_files_in(&fixture.out().join("BaseAssetGUID")),
        vec!["2002 [derived].xml".to_owned()]
    );
}

#[test]
fn empty_template_list_selects_nothing_even_with_base_asset_guid() {
    // C# loops `foreach value in templates_used`; with zero entries the body
    // (and therefore the BaseAssetGUID shortcut) never runs.
    let fixture = Fixture::new();
    let mut options = fixture.options(&[]);
    options.templates = TemplateList::Lines(Vec::new());
    let summary = run_legacy_split(&options).unwrap();
    assert_eq!(summary.assets_scanned, 28);
    assert_eq!(summary.assets_matched, 0);
    assert_eq!(summary.extracted_top_level, 0);
    assert_eq!(summary.extracted_base_asset, 0);
    assert!(xml_files_in(&fixture.out()).is_empty());
    // Directory.CreateDirectory(BaseAssetGUID) runs before the loop in C#.
    assert!(fixture.out().join("BaseAssetGUID").is_dir());
    assert!(xml_files_in(&fixture.out().join("BaseAssetGUID")).is_empty());
}

#[test]
fn guid_lookup_extracts_single_asset_and_recurses_base_chain_with_fix() {
    let fixture = Fixture::new();
    let mut options = fixture.options(&["ThisListIsIgnoredInGuidMode"]);
    options.guid_only = Some("2002".to_owned());
    options.fix = true;
    let summary = run_legacy_split(&options).unwrap();
    // -g does not scan definitions; it found 2002 and recursively its base 1001.
    assert_eq!(summary.assets_scanned, 0);
    assert_eq!(summary.assets_matched, 2);
    assert_eq!(summary.extracted_top_level, 1);
    assert_eq!(summary.extracted_base_asset, 1);
    assert_eq!(summary.merged_template_assets, 1);
    assert_eq!(summary.fixed_dependencies, 1);
    assert_eq!(summary.formatted_files, 2);

    let out = fixture.out();
    assert_eq!(
        xml_files_in(&out),
        sorted(vec![
            "1001 [guild_origin].xml".to_owned(),
            "2002 [derived].xml".to_owned(),
        ])
    );
    assert_eq!(
        xml_files_in(&out.join("BaseAssetGUID")),
        vec!["2002 [derived].xml".to_owned()]
    );

    // The BaseAssetGUID folder keeps the raw extracted derived asset.
    let raw = parse_path(&out.join("BaseAssetGUID").join("2002 [derived].xml"));
    let root = raw.root_element().unwrap();
    let modop = raw.child(root, "ModOp").unwrap();
    let asset = raw.child(modop, "Asset").unwrap();
    assert_eq!(
        text_at(&raw, asset, &["BaseAssetGUID"]).as_deref(),
        Some("1001")
    );
    assert_eq!(
        text_at(&raw, asset, &["Values", "Standard", "GUID"]).as_deref(),
        Some("2002")
    );
    assert!(at(&raw, asset, &["Template"]).is_none());
    assert!(has_descendant_named(&raw, "VectorElement"));

    // The top-level fixed asset was merged onto the merged base 1001.
    let fixed = parse_path(&out.join("2002 [derived].xml"));
    assert_eq!(modop_guid(&fixed), "2002");
    let (_, values) = asset_values(&fixed);
    assert_eq!(
        text_at(&fixed, values, &["Standard", "GUID"]).as_deref(),
        Some("2002")
    );
    assert_eq!(
        text_at(&fixed, values, &["Standard", "Name"]).as_deref(),
        Some("derived")
    );
    assert_eq!(
        text_at(&fixed, values, &["Foo", "Bar"]).as_deref(),
        Some("derived-bar")
    );
    // Retained from the merged base: template property, default, and
    // InfoDescription that the derived asset did not override.
    assert_eq!(
        text_at(&fixed, values, &["OnlyTemplate"]).as_deref(),
        Some("from-template")
    );
    assert_eq!(
        text_at(&fixed, values, &["Standard", "BuildNumber"]).as_deref(),
        Some("99")
    );
    assert_eq!(
        text_at(&fixed, values, &["Standard", "InfoDescription"]).as_deref(),
        Some("900001")
    );
    assert_eq!(
        text_at(&fixed, values, &["Building", "AssociatedRegions"]).as_deref(),
        Some("Africa")
    );
    // BaseAssetGUID paths are skipped by FixFile and VectorElements are removed.
    assert!(!has_descendant_named(&fixed, "BaseAssetGUID"));
    assert!(!has_descendant_named(&fixed, "VectorElement"));
    // Foo/Bar kept its position and lost the source attribute during replacement.
    let foo = at(&fixed, values, &["Foo"]).unwrap();
    assert_eq!(element_names(&fixed, foo), vec!["Bar", "Empty", "Extra"]);
    let bar = fixed.child(foo, "Bar").unwrap();
    assert!(
        fixed.attrs(bar).is_empty(),
        "FixFile copies InnerText only, not attributes"
    );
    // FixFile replaces paths present in the derived asset but keeps children
    // of the base that the derived asset does not mention: the merged base
    // had two cost items, the derived asset only overrides the first.
    let fixed_costs = at(&fixed, values, &["Building", "Cost", "Costs"]).unwrap();
    let fixed_items: Vec<NodeId> = fixed.children_named(fixed_costs, "Item").collect();
    assert_eq!(fixed_items.len(), 2);
    assert_eq!(
        text_at(&fixed, fixed_items[0], &["Amount"]).as_deref(),
        Some("77")
    );
    assert_eq!(
        text_at(&fixed, fixed_items[0], &["Ingredient"]).as_deref(),
        Some("1010017")
    );
    assert_eq!(
        text_at(&fixed, fixed_items[1], &["Amount"]).as_deref(),
        Some("43")
    );
    // The derived asset sets AssociatedRegions=Africa, so the inherited
    // second base item receives the Africa table (index 2 = 114356).
    assert_eq!(
        text_at(&fixed, fixed_items[1], &["Ingredient"]).as_deref(),
        Some("114356")
    );

    // -g with a GUID that does not exist writes nothing, does not error, and
    // now reports a warning instead of silently doing nothing.
    let fixture2 = Fixture::new();
    let mut options = fixture2.options(&["Guildhouse"]);
    options.guid_only = Some("999999".to_owned());
    let summary = run_legacy_split(&options).unwrap();
    assert_eq!(summary.assets_matched, 0);
    assert!(xml_files_in(&fixture2.out()).is_empty());
    assert!(xml_files_in(&fixture2.out().join("BaseAssetGUID")).is_empty());
    assert!(
        summary
            .warnings
            .iter()
            .any(|warning| warning.contains("999999") && warning.contains("not found")),
        "{:?}",
        summary.warnings
    );
}

#[test]
fn dependency_fixing_skips_pamsy_and_resolves_sorted_base_chains() {
    // C# Main lines 410-443: iterate BaseAssetGUID files, skip any path
    // containing "PaMSy", find the matching `<base> [*.xml` top-level file and
    // write the fixed derived asset to the top level. All bases are already
    // selected here, so the -f base-completion pass adds nothing; the PaMSy
    // skip stays a deliberate compatibility exception.
    let fixture = Fixture::new();
    let assets_xml = r#"<AssetList><Groups><Group><Assets>
      <Asset><Template>Guildhouse</Template><Values><Standard><GUID>1001</GUID><Name>base</Name></Standard></Values></Asset>
      <Asset><BaseAssetGUID>1001</BaseAssetGUID><Values><Standard><GUID>9001</GUID><Name>PaMSy_child</Name></Standard></Values></Asset>
      <Asset><BaseAssetGUID>1001</BaseAssetGUID><Values><Standard><GUID>9002</GUID><Name>normal_child</Name></Standard></Values></Asset>
      <Asset><BaseAssetGUID>9002</BaseAssetGUID><Values><Standard><GUID>9003</GUID><Name>chain_child</Name></Standard></Values></Asset>
    </Assets></Group></Groups></AssetList>"#;
    fs::write(&fixture.assets, assets_xml).unwrap();
    let mut options = fixture.options(&["Guildhouse"]);
    options.fix = true;
    let summary = run_legacy_split(&options).unwrap();
    assert_eq!(summary.assets_scanned, 4);
    assert_eq!(summary.assets_matched, 4);
    assert_eq!(summary.extracted_top_level, 1); // 1001 base
    assert_eq!(summary.extracted_base_asset, 3);
    assert_eq!(summary.dependency_bases_extracted, 0);
    assert_eq!(summary.merged_template_assets, 1); // 1001
    assert_eq!(summary.fixed_dependencies, 2); // 9002 is fixed; 9001 is skipped for PaMSy
    assert_eq!(summary.formatted_files, 3); // 1001, 9002, 9003
    assert!(summary.warnings.is_empty(), "{:?}", summary.warnings);

    let out = fixture.out();
    assert_eq!(
        xml_files_in(&out),
        sorted(vec![
            "1001 [base].xml".to_owned(),
            "9002 [normal_child].xml".to_owned(),
            "9003 [chain_child].xml".to_owned(),
        ])
    );
    assert_eq!(
        xml_files_in(&out.join("BaseAssetGUID")),
        sorted(vec![
            "9001 [PaMSy_child].xml".to_owned(),
            "9002 [normal_child].xml".to_owned(),
            "9003 [chain_child].xml".to_owned(),
        ])
    );
    // The PaMSy derived asset stays only in BaseAssetGUID/.
    assert!(!out.join("9001 [PaMSy_child].xml").exists());

    // 9003 was merged onto the fixed 9002 file, which inherited Guildhouse.
    let chain = parse_path(&out.join("9003 [chain_child].xml"));
    assert_eq!(modop_guid(&chain), "9003");
    let (_, values) = asset_values(&chain);
    assert_eq!(
        text_at(&chain, values, &["Standard", "GUID"]).as_deref(),
        Some("9003")
    );
    assert_eq!(
        text_at(&chain, values, &["Standard", "Name"]).as_deref(),
        Some("chain_child")
    );
    let root = chain.root_element().unwrap();
    let modop = chain.child(root, "ModOp").unwrap();
    let asset = chain.child(modop, "Asset").unwrap();
    assert_eq!(
        text_at(&chain, asset, &["Template"]).as_deref(),
        Some("Guildhouse")
    );
    assert!(!has_descendant_named(&chain, "BaseAssetGUID"));
}

#[test]
fn asset_fields_are_read_from_direct_children_not_nested_descendants() {
    // Fixed C# defect: xmlGetValue(clone, "//Template"), "//BaseAssetGUID" and
    // "//Values/Standard/GUID|Name" searched every descendant. Assets 2 and 3
    // have no direct Template/BaseAssetGUID but contain nested ones; asset 4
    // has a nested Values before its direct Values. C# would select asset 2/3
    // through the nested Guildhouse template, route asset 2 to BaseAssetGUID,
    // and name asset 4 from the nested GUID 3 / "inner".
    let fixture = Fixture::new();
    let assets_xml = r#"<AssetList><Groups><Group><Assets>
      <Asset><Template>Guildhouse</Template><Values><Standard><GUID>1</GUID><Name>base</Name></Standard></Values></Asset>
      <Asset><Values><Standard><GUID>2</GUID><Name>nested</Name></Standard><Nested><Template>Guildhouse</Template><BaseAssetGUID>1</BaseAssetGUID></Nested></Values></Asset>
      <Asset><Values><Standard><GUID>3</GUID><Name>nested_template_only</Name></Standard><Nested><Template>Guildhouse</Template></Nested></Values></Asset>
      <Asset><Template>Guildhouse</Template><Outer><Values><Standard><GUID>3</GUID><Name>inner</Name></Standard></Values></Outer><Values><Standard><GUID>4</GUID><Name>direct</Name></Standard></Values></Asset>
    </Assets></Group></Groups></AssetList>"#;
    fs::write(&fixture.assets, assets_xml).unwrap();

    let assets = Document::parse_bytes(assets_xml.as_bytes()).unwrap();
    let selection = scan_template_selection(&assets, &["Guildhouse".to_owned()]);
    assert_eq!(selection.assets_scanned, 4);
    assert_eq!(selection.matched, 2); // assets 1 and 4 only
    assert_eq!(selection.matched_with_base_asset_guid, 0);
    assert_eq!(selection.per_template.get("Guildhouse"), Some(&2));
    assert_eq!(selection.per_template.len(), 1);

    let summary = run_legacy_split(&fixture.options(&["Guildhouse"])).unwrap();
    assert_eq!(summary.assets_scanned, 4);
    assert_eq!(summary.assets_matched, 2);
    assert_eq!(summary.extracted_top_level, 2);
    assert_eq!(summary.extracted_base_asset, 0);
    let out = fixture.out();
    assert_eq!(
        xml_files_in(&out),
        sorted(vec!["1 [base].xml".to_owned(), "4 [direct].xml".to_owned(),])
    );
    assert!(xml_files_in(&out.join("BaseAssetGUID")).is_empty());
    // Asset 4's direct Values fields win for naming and GUID; the nested
    // Outer/Values content is still carried inside the subtree.
    let extracted = parse_path(&out.join("4 [direct].xml"));
    assert_eq!(modop_guid(&extracted), "4");
    let (_, values) = asset_values(&extracted);
    let root = extracted.root_element().unwrap();
    let modop = extracted.child(root, "ModOp").unwrap();
    let asset = extracted.child(modop, "Asset").unwrap();
    assert_eq!(
        text_at(&extracted, values, &["Standard", "GUID"]).as_deref(),
        Some("4")
    );
    assert_eq!(
        text_at(&extracted, values, &["Standard", "Name"]).as_deref(),
        Some("direct")
    );
    assert_eq!(
        text_at(&extracted, asset, &["Outer", "Values", "Standard", "GUID"]).as_deref(),
        Some("3")
    );
    assert!(!out.join("3 [inner].xml").exists());
    assert!(!out.join("3 [nested_template_only].xml").exists());
    assert!(!out.join("2 [nested].xml").exists());
}

#[test]
fn normal_mode_fix_extracts_unselected_base_assets() {
    // Fixed C# defect: with -f in normal mode, C# only fixed derived assets
    // whose base was selected by the template list (it recursed only for -g).
    // Here BaseOnly is not selected by "Guildhouse", so the base chain is now
    // extracted on demand and the derived asset is completed.
    let fixture = Fixture::new();
    let assets_xml = r#"<AssetList><Groups><Group><Assets>
      <Asset><Template>BaseOnly</Template><Values><Standard><GUID>1001</GUID><Name>hidden_base</Name></Standard><Keep>base</Keep></Values></Asset>
      <Asset><BaseAssetGUID>1001</BaseAssetGUID><Values><Standard><GUID>6000</GUID><Name>child</Name></Standard><Added>from-child</Added></Values></Asset>
    </Assets></Group></Groups></AssetList>"#;
    fs::write(&fixture.assets, assets_xml).unwrap();
    let mut options = fixture.options(&["Guildhouse"]);
    options.fix = true;
    let summary = run_legacy_split(&options).unwrap();
    assert_eq!(summary.assets_scanned, 2);
    assert_eq!(summary.assets_matched, 1); // only the derived asset is selected
    assert_eq!(summary.extracted_top_level, 1); // on-demand base
    assert_eq!(summary.extracted_base_asset, 1);
    assert_eq!(summary.dependency_bases_extracted, 1);
    assert_eq!(summary.merged_template_assets, 0); // BaseOnly is not in the fixlist
    assert_eq!(summary.fixed_dependencies, 1);
    assert_eq!(summary.formatted_files, 2);
    assert!(summary.warnings.is_empty(), "{:?}", summary.warnings);

    let out = fixture.out();
    assert_eq!(
        xml_files_in(&out),
        sorted(vec![
            "1001 [hidden_base].xml".to_owned(),
            "6000 [child].xml".to_owned(),
        ])
    );
    assert_eq!(
        xml_files_in(&out.join("BaseAssetGUID")),
        vec!["6000 [child].xml".to_owned()]
    );
    let fixed = parse_path(&out.join("6000 [child].xml"));
    assert_eq!(modop_guid(&fixed), "6000");
    let root = fixed.root_element().unwrap();
    let modop = fixed.child(root, "ModOp").unwrap();
    let asset = fixed.child(modop, "Asset").unwrap();
    let (_, values) = asset_values(&fixed);
    assert_eq!(
        text_at(&fixed, asset, &["Template"]).as_deref(),
        Some("BaseOnly")
    );
    assert_eq!(
        text_at(&fixed, values, &["Standard", "GUID"]).as_deref(),
        Some("6000")
    );
    assert_eq!(
        text_at(&fixed, values, &["Standard", "Name"]).as_deref(),
        Some("child")
    );
    assert_eq!(text_at(&fixed, values, &["Keep"]).as_deref(), Some("base"));
    assert_eq!(
        text_at(&fixed, values, &["Added"]).as_deref(),
        Some("from-child")
    );
    assert!(!has_descendant_named(&fixed, "BaseAssetGUID"));
}

#[test]
fn normal_mode_fix_merges_unselected_fixlist_base_before_dependency_fix() {
    // The on-demand base (Product, a fixlist template not selected by
    // "Guildhouse") is extracted before the merge stage, so its template
    // defaults reach the fixed derived asset. In C# the base was never
    // extracted and the derived asset was silently left unfixed.
    let fixture = Fixture::new();
    let assets_xml = r#"<AssetList><Groups><Group><Assets>
      <Asset><Template>Product</Template><Values><Standard><GUID>1001</GUID><Name>hidden_product</Name></Standard><Cost><Costs><Item><Amount>70</Amount><VectorElement>v</VectorElement></Item></Costs></Cost></Values></Asset>
      <Asset><BaseAssetGUID>1001</BaseAssetGUID><Values><Standard><GUID>6000</GUID><Name>child</Name></Standard><Added>from-child</Added></Values></Asset>
    </Assets></Group></Groups></AssetList>"#;
    fs::write(&fixture.assets, assets_xml).unwrap();
    let mut options = fixture.options(&["Guildhouse"]);
    options.fix = true;
    let summary = run_legacy_split(&options).unwrap();
    assert_eq!(summary.assets_scanned, 2);
    assert_eq!(summary.assets_matched, 1);
    assert_eq!(summary.extracted_top_level, 1);
    assert_eq!(summary.extracted_base_asset, 1);
    assert_eq!(summary.dependency_bases_extracted, 1);
    assert_eq!(summary.merged_template_assets, 1);
    assert_eq!(summary.fixed_dependencies, 1);
    assert_eq!(summary.formatted_files, 2);
    assert_eq!(summary.ingredients_added, 2); // one cost item in each top-level file
    assert!(summary.warnings.is_empty(), "{:?}", summary.warnings);

    let out = fixture.out();
    assert_eq!(
        xml_files_in(&out),
        sorted(vec![
            "1001 [hidden_product].xml".to_owned(),
            "6000 [child].xml".to_owned(),
        ])
    );
    assert_eq!(
        xml_files_in(&out.join("BaseAssetGUID")),
        vec!["6000 [child].xml".to_owned()]
    );

    // On-demand base: rebuilt from the Product template, not left raw.
    let base = parse_path(&out.join("1001 [hidden_product].xml"));
    assert_eq!(modop_guid(&base), "1001");
    let root = base.root_element().unwrap();
    let modop = base.child(root, "ModOp").unwrap();
    let asset = base.child(modop, "Asset").unwrap();
    let (_, base_values) = asset_values(&base);
    assert_eq!(
        text_at(&base, asset, &["Template"]).as_deref(),
        Some("Product")
    );
    assert_eq!(
        text_at(&base, base_values, &["Standard", "Version"]).as_deref(),
        Some("main")
    );
    assert_eq!(
        text_at(&base, base_values, &["Cost", "Costs", "Item", "Amount"]).as_deref(),
        Some("70")
    );
    assert_eq!(
        text_at(&base, base_values, &["Cost", "Costs", "Item", "Ingredient"]).as_deref(),
        Some("1010017")
    );
    assert!(!has_descendant_named(&base, "VectorElement"));

    // Derived asset merged onto the rebuilt base.
    let fixed = parse_path(&out.join("6000 [child].xml"));
    assert_eq!(modop_guid(&fixed), "6000");
    let root = fixed.root_element().unwrap();
    let modop = fixed.child(root, "ModOp").unwrap();
    let asset = fixed.child(modop, "Asset").unwrap();
    let (_, values) = asset_values(&fixed);
    assert_eq!(
        text_at(&fixed, asset, &["Template"]).as_deref(),
        Some("Product")
    );
    assert_eq!(
        text_at(&fixed, values, &["Standard", "GUID"]).as_deref(),
        Some("6000")
    );
    assert_eq!(
        text_at(&fixed, values, &["Standard", "Name"]).as_deref(),
        Some("child")
    );
    assert_eq!(
        text_at(&fixed, values, &["Standard", "Version"]).as_deref(),
        Some("main")
    );
    assert_eq!(
        text_at(&fixed, values, &["Added"]).as_deref(),
        Some("from-child")
    );
    // Base-only cost survives; formatXML adds the Ingredient.
    assert_eq!(
        text_at(&fixed, values, &["Cost", "Costs", "Item", "Amount"]).as_deref(),
        Some("70")
    );
    assert_eq!(
        text_at(&fixed, values, &["Cost", "Costs", "Item", "Ingredient"]).as_deref(),
        Some("1010017")
    );
    assert!(!has_descendant_named(&fixed, "BaseAssetGUID"));
    assert!(!has_descendant_named(&fixed, "VectorElement"));
}

#[test]
fn fix_chains_resolve_regardless_of_sorted_filename_order() {
    // Fixed C# defect: the single -f pass followed directory (here sorted)
    // order. Leaf 7000 sorts before its base 8000, so the old single pass
    // would leave 7000 unfixed; the fixpoint resolves it on the second round.
    let fixture = Fixture::new();
    let assets_xml = r#"<AssetList><Groups><Group><Assets>
      <Asset><Template>Guildhouse</Template><Values><Standard><GUID>1001</GUID><Name>root</Name></Standard></Values></Asset>
      <Asset><BaseAssetGUID>1001</BaseAssetGUID><Values><Standard><GUID>8000</GUID><Name>mid</Name></Standard></Values></Asset>
      <Asset><BaseAssetGUID>8000</BaseAssetGUID><Values><Standard><GUID>7000</GUID><Name>leaf</Name></Standard></Values></Asset>
    </Assets></Group></Groups></AssetList>"#;
    fs::write(&fixture.assets, assets_xml).unwrap();
    let mut options = fixture.options(&["Guildhouse"]);
    options.fix = true;
    let summary = run_legacy_split(&options).unwrap();
    assert_eq!(summary.assets_scanned, 3);
    assert_eq!(summary.assets_matched, 3);
    assert_eq!(summary.extracted_top_level, 1); // 1001
    assert_eq!(summary.extracted_base_asset, 2); // 7000, 8000
    assert_eq!(summary.dependency_bases_extracted, 0); // all bases were selected
    assert_eq!(summary.merged_template_assets, 1);
    assert_eq!(summary.fixed_dependencies, 2); // 7000 only resolves on round 2
    assert_eq!(summary.formatted_files, 3);
    assert!(summary.warnings.is_empty(), "{:?}", summary.warnings);

    let out = fixture.out();
    assert_eq!(
        xml_files_in(&out),
        sorted(vec![
            "1001 [root].xml".to_owned(),
            "7000 [leaf].xml".to_owned(),
            "8000 [mid].xml".to_owned(),
        ])
    );
    assert_eq!(
        xml_files_in(&out.join("BaseAssetGUID")),
        sorted(vec![
            "7000 [leaf].xml".to_owned(),
            "8000 [mid].xml".to_owned(),
        ])
    );
    let leaf = parse_path(&out.join("7000 [leaf].xml"));
    assert_eq!(modop_guid(&leaf), "7000");
    let root = leaf.root_element().unwrap();
    let modop = leaf.child(root, "ModOp").unwrap();
    let asset = leaf.child(modop, "Asset").unwrap();
    let (_, values) = asset_values(&leaf);
    assert_eq!(
        text_at(&leaf, asset, &["Template"]).as_deref(),
        Some("Guildhouse")
    );
    assert_eq!(
        text_at(&leaf, values, &["Standard", "GUID"]).as_deref(),
        Some("7000")
    );
    assert_eq!(
        text_at(&leaf, values, &["Standard", "Name"]).as_deref(),
        Some("leaf")
    );
    assert!(!has_descendant_named(&leaf, "BaseAssetGUID"));
}

#[test]
fn missing_base_guid_is_reported_instead_of_silently_skipped() {
    // Fixed C# defect: an unresolvable base simply produced no top-level file.
    let fixture = Fixture::new();
    let assets_xml = r#"<AssetList><Groups><Group><Assets>
      <Asset><BaseAssetGUID>9999</BaseAssetGUID><Values><Standard><GUID>9100</GUID><Name>orphan</Name></Standard></Values></Asset>
    </Assets></Group></Groups></AssetList>"#;
    fs::write(&fixture.assets, assets_xml).unwrap();
    let mut options = fixture.options(&["Guildhouse"]);
    options.fix = true;
    let summary = run_legacy_split(&options).unwrap();
    assert_eq!(summary.assets_scanned, 1);
    assert_eq!(summary.assets_matched, 1);
    assert_eq!(summary.extracted_top_level, 0);
    assert_eq!(summary.extracted_base_asset, 1);
    assert_eq!(summary.dependency_bases_extracted, 0);
    assert_eq!(summary.fixed_dependencies, 0);
    assert_eq!(summary.formatted_files, 0);
    assert!(
        summary
            .warnings
            .iter()
            .any(|warning| warning.contains("9999") && warning.contains("not found in assets.xml")),
        "{:?}",
        summary.warnings
    );
    assert!(
        summary
            .warnings
            .iter()
            .any(|warning| warning.contains("9100 [orphan].xml") && warning.contains("not fixed")),
        "{:?}",
        summary.warnings
    );
    let out = fixture.out();
    assert!(xml_files_in(&out).is_empty());
    assert_eq!(
        xml_files_in(&out.join("BaseAssetGUID")),
        vec!["9100 [orphan].xml".to_owned()]
    );
}

#[test]
fn output_names_follow_localization_fallback_truncation_and_sanitizing() {
    let translator: std::collections::HashMap<String, String> = [
        ("1004".to_owned(), "Localized Building".to_owned()),
        ("2000".to_owned(), "X".repeat(80)),
        ("2001".to_owned(), String::new()),
    ]
    .into_iter()
    .collect();
    // C# makeFileName: translation replaces Name only when non-empty.
    assert_eq!(
        make_file_name("1004", "Original", Some(&translator)),
        "1004 [Localized Building].xml"
    );
    assert_eq!(
        make_file_name("1005", "Original", Some(&translator)),
        "1005 [Original].xml"
    );
    assert_eq!(
        make_file_name("2001", "Fallback", Some(&translator)),
        "2001 [Fallback].xml"
    );
    // Name truncated to 64 characters, before replacing invalid characters.
    assert_eq!(
        make_file_name("1", &"x".repeat(70), None),
        format!("1 [{}].xml", "x".repeat(64))
    );
    assert_eq!(
        make_file_name("1", "a/b:c*d?e\"f<g>h|i\\j", None),
        "1 [a_b_c_d_e_f_g_h_i_j].xml"
    );
    // Safety fix: the GUID part is sanitized too, so it cannot escape <out>.
    let escaped = make_file_name("../evil", "name", None);
    assert_eq!(escaped, ".._evil [name].xml");
    assert!(!escaped.contains('/') && !escaped.contains('\\'));
    // Translation can be longer than 64 characters as well.
    assert_eq!(
        make_file_name("2000", "Original", Some(&translator)),
        format!("2000 [{}].xml", "X".repeat(64))
    );
}

// ---------------------------------------------------------------------------
// Template + properties merge and FixFile
// ---------------------------------------------------------------------------

#[test]
fn fixlist_merge_builds_complete_asset_from_template_defaults_and_values() {
    let fixture = Fixture::new();
    let options = fixture.options(&["Guildhouse"]);
    let summary = run_legacy_split(&options).unwrap();
    assert_eq!(summary.merged_template_assets, 7);
    assert_eq!(summary.comments_inserted, 0);
    assert_eq!(summary.vector_elements_removed, 0);
    // 1001 (2) + 1010 (2; the third item already has an Ingredient) +
    // 1020 (6) + the template-provided Cost Item of 1002, 1003 and 1004 (1 each).
    assert_eq!(summary.ingredients_added, 13);
    assert_eq!(summary.fixed_dependencies, 0);

    let out = fixture.out();
    let doc = parse_path(&out.join("1001 [guild_origin].xml"));
    assert_eq!(modop_guid(&doc), "1001");
    let (modop, values) = asset_values(&doc);
    // Wrapper shape from C# lines 704-708 / 376.
    assert_eq!(doc.attr(modop, "Type").as_deref(), Some("Replace"));
    assert_eq!(doc.attr(modop, "Path").as_deref(), Some("/"));
    let asset = doc.child(modop, "Asset").unwrap();
    assert_eq!(element_names(&doc, asset), vec!["Template", "Values"]);
    assert_eq!(text_at(&doc, values, &["Template"]).as_deref(), None);
    assert_eq!(
        text_at(&doc, asset, &["Template"]).as_deref(),
        Some("Guildhouse")
    );

    // Template properties come first, then missing defaults, then replaced
    // values: Standard = Comments, InfoDescription(0->900001), Version(->custom),
    // BuildNumber(99), GUID(1001), Name(guild_origin).
    let standard = doc.child(values, "Standard").unwrap();
    assert_eq!(
        element_names(&doc, standard),
        vec![
            "Comments",
            "InfoDescription",
            "Version",
            "BuildNumber",
            "GUID",
            "Name"
        ]
    );
    assert_eq!(
        text_at(&doc, standard, &["InfoDescription"]).as_deref(),
        Some("900001")
    );
    assert_eq!(
        text_at(&doc, standard, &["Version"]).as_deref(),
        Some("custom")
    );
    assert_eq!(
        text_at(&doc, standard, &["BuildNumber"]).as_deref(),
        Some("99")
    );
    assert_eq!(text_at(&doc, standard, &["GUID"]).as_deref(), Some("1001"));
    assert_eq!(
        text_at(&doc, standard, &["Name"]).as_deref(),
        Some("guild_origin")
    );
    // Template <Comments /> stays an empty element.
    let comments_node = doc.child(standard, "Comments").unwrap();
    assert_eq!(doc.children(comments_node).count(), 0);

    // Foo: template Bar is replaced from the asset (attributes dropped), Empty
    // is retained from the template, Extra comes from properties defaults.
    let foo = doc.child(values, "Foo").unwrap();
    assert_eq!(element_names(&doc, foo), vec!["Bar", "Empty", "Extra"]);
    assert_eq!(
        text_at(&doc, foo, &["Bar"]).as_deref(),
        Some("original-bar")
    );
    assert!(doc.attrs(doc.child(foo, "Bar").unwrap()).is_empty());
    assert_eq!(
        text_at(&doc, foo, &["Extra"]).as_deref(),
        Some("extra-default")
    );
    assert_eq!(
        text_at(&doc, values, &["OnlyTemplate"]).as_deref(),
        Some("from-template")
    );

    // Building: template AssociatedRegions is replaced; Cost Items are created
    // from the asset, VectorElements removed by FixFile, Ingredients added by
    // formatXML (default table, no Africa region).
    let building = doc.child(values, "Building").unwrap();
    assert_eq!(
        element_names(&doc, building),
        vec!["AssociatedRegions", "Cost"]
    );
    assert_eq!(
        text_at(&doc, building, &["AssociatedRegions"]).as_deref(),
        Some("Colony01")
    );
    let costs = at(&doc, values, &["Building", "Cost", "Costs"]).unwrap();
    let items: Vec<NodeId> = doc.children_named(costs, "Item").collect();
    assert_eq!(items.len(), 2);
    assert_eq!(element_names(&doc, items[0]), vec!["Amount", "Ingredient"]);
    assert_eq!(element_names(&doc, items[1]), vec!["Amount", "Ingredient"]);
    assert_eq!(text_at(&doc, items[0], &["Amount"]).as_deref(), Some("42"));
    assert_eq!(text_at(&doc, items[1], &["Amount"]).as_deref(), Some("43"));
    assert_eq!(
        text_at(&doc, items[0], &["Ingredient"]).as_deref(),
        Some("1010017")
    );
    assert_eq!(
        text_at(&doc, items[1], &["Ingredient"]).as_deref(),
        Some("1010196")
    );
    assert!(!has_descendant_named(&doc, "VectorElement"));
    assert!(!has_descendant_named(&doc, "BaseAssetGUID"));
    // No comments when -c is off.
    let root = doc.root_element().unwrap();
    assert!(
        doc.descendants(root)
            .all(|node| doc.node_kind(node) != Some(NodeKind::Comment))
    );

    // GuildhouseItem is in the fixlist too and uses its own template.
    let item_doc = parse_path(&out.join("4004 [guild_item].xml"));
    let (_, item_values) = asset_values(&item_doc);
    assert_eq!(
        text_at(&item_doc, item_values, &["Item", "Some"]).as_deref(),
        Some("asset-some")
    );
    // Template-only children from Guildhouse must not leak into GuildhouseItem.
    assert!(at(&item_doc, item_values, &["Foo"]).is_none());
    assert_eq!(
        text_at(&item_doc, item_values, &["Standard", "Version"]).as_deref(),
        Some("main")
    );

    // Product is a fixlist template as well.
    let product_doc = parse_path(&out.join("1020 [default_cost].xml"));
    let (_, product_values) = asset_values(&product_doc);
    assert_eq!(
        text_at(
            &product_doc,
            product_values,
            &["Building", "Cost", "Costs", "Item", "Amount"]
        )
        .as_deref(),
        Some("1")
    );
}

#[test]
fn non_fixlist_templates_are_extracted_but_not_merged() {
    let fixture = Fixture::new();
    let options = fixture.options(&["VectorOnly"]);
    let summary = run_legacy_split(&options).unwrap();
    assert_eq!(summary.assets_matched, 2); // 6012 + BaseAssetGUID 2002
    assert_eq!(summary.extracted_top_level, 1);
    assert_eq!(summary.extracted_base_asset, 1);
    assert_eq!(summary.merged_template_assets, 0);
    assert_eq!(summary.formatted_files, 1);
    // formatXML removes both VectorElements (one is outside any Item) and
    // adds the default Ingredient to the now-empty Cost Item.
    assert_eq!(summary.vector_elements_removed, 2);
    assert_eq!(summary.ingredients_added, 1);
    let doc = parse_path(&fixture.out().join("6012 [vector_only].xml"));
    let (_, values) = asset_values(&doc);
    assert!(!has_descendant_named(&doc, "VectorElement"));
    let empty_container = doc.child(values, "VectorContainer").unwrap();
    assert!(doc.children(empty_container).count() == 0);
    assert_eq!(
        text_at(&doc, values, &["Cost", "Costs", "Item", "Ingredient"]).as_deref(),
        Some("1010017")
    );
    assert!(at(&doc, values, &["Cost", "Costs", "Item", "Amount"]).is_none());
    // No template merge happened: only the original Standard fields exist.
    let standard = doc.child(values, "Standard").unwrap();
    assert_eq!(element_names(&doc, standard), vec!["GUID", "Name"]);
}

#[test]
fn format_inserts_africa_or_default_ingredients_and_preserves_existing_ones() {
    let fixture = Fixture::new();
    let options = fixture.options(&["Guildhouse"]);
    let summary = run_legacy_split(&options).unwrap();
    assert_eq!(summary.ingredients_added, 13);
    let out = fixture.out();

    // 1010: Africa array; an existing Ingredient is kept and no duplicate is added.
    let africa = parse_path(&out.join("1010 [africa].xml"));
    let (_, values) = asset_values(&africa);
    assert_eq!(
        text_at(&africa, values, &["Building", "AssociatedRegions"]).as_deref(),
        Some("Africa")
    );
    let items: Vec<NodeId> = africa
        .children_named(
            at(&africa, values, &["Building", "Cost", "Costs"]).unwrap(),
            "Item",
        )
        .collect();
    assert_eq!(items.len(), 3);
    let ingredients: Vec<Option<String>> = items
        .iter()
        .map(|item| text_at(&africa, *item, &["Ingredient"]))
        .collect();
    assert_eq!(
        ingredients,
        vec![
            Some("1010017".to_owned()),
            Some("114356".to_owned()),
            Some("999".to_owned())
        ]
    );
    assert!(!has_descendant_named(&africa, "VectorElement"));

    // 1020: default array on Items 1..6; Item 7 gets no Ingredient.
    let default = parse_path(&out.join("1020 [default_cost].xml"));
    let (_, values) = asset_values(&default);
    let items: Vec<NodeId> = default
        .children_named(
            at(&default, values, &["Building", "Cost", "Costs"]).unwrap(),
            "Item",
        )
        .collect();
    assert_eq!(items.len(), 7);
    let ingredients: Vec<Option<String>> = items
        .iter()
        .map(|item| text_at(&default, *item, &["Ingredient"]))
        .collect();
    assert_eq!(
        ingredients,
        vec![
            Some("1010017".to_owned()),
            Some("1010196".to_owned()),
            Some("1010205".to_owned()),
            Some("1010218".to_owned()),
            Some("1010207".to_owned()),
            Some("1010202".to_owned()),
            None,
        ]
    );
    assert_eq!(
        text_at(&default, items[6], &["Amount"]).as_deref(),
        Some("7")
    );
    assert!(!has_descendant_named(&default, "VectorElement"));
}

#[test]
fn format_document_enforces_comment_gating_and_ignores_markup_elements() {
    let xml = r#"<ModOps><ModOp GUID="1" Type="Replace" Path="/"><Asset><Template>T</Template><Values>
      <Name>900001</Name>
      <InfoDescription>900001</InfoDescription>
      <InfoDescription><Nested>900001</Nested></InfoDescription>
      <Text>900002</Text>
      <Item><VectorElement>v</VectorElement><Ingredient>pre</Ingredient></Item>
    </Values></Asset></ModOp></ModOps>"#;
    let mut doc = Document::parse(xml).unwrap();
    let property_names: HashSet<String> = ["InfoDescription", "Text"]
        .iter()
        .map(|s| (*s).to_owned())
        .collect();
    let translator: std::collections::HashMap<String, String> = [
        ("900001".to_owned(), "Hello -- World!".to_owned()),
        ("900002".to_owned(), "abc".to_owned()),
    ]
    .into_iter()
    .collect();
    let report = format_document(&mut doc, true, &property_names, &translator).unwrap();
    assert_eq!(report.vector_elements_removed, 1);
    assert_eq!(report.comments_inserted, 1);
    assert_eq!(report.ingredients_added, 0);
    assert_eq!(report.template.as_deref(), Some("T"));

    let (_, values) = asset_values(&doc);
    let info_nodes: Vec<NodeId> = doc.children_named(values, "InfoDescription").collect();
    assert_eq!(info_nodes.len(), 2);
    // First InfoDescription: translated, no markup -> comment inserted after it.
    let next = doc.next_sibling(info_nodes[0]).expect("comment sibling");
    assert_eq!(doc.node_kind(next), Some(NodeKind::Comment));
    assert_eq!(doc.comment(next), Some(" Hello - World "));
    // Second InfoDescription has child markup -> no comment after it.
    let second_next = doc.next_sibling(info_nodes[1]);
    assert!(second_next.is_none_or(|node| doc.node_kind(node) != Some(NodeKind::Comment)));
    // Name is not in the property-name list -> no comment even though translated.
    assert!(
        doc.node_kind(
            doc.next_sibling(doc.child(values, "Name").unwrap())
                .unwrap()
        ) != Some(NodeKind::Comment)
    );
    // Text translation has length 3 -> skipped by the `<= 3` rule.
    assert!(
        doc.node_kind(
            doc.next_sibling(doc.child(values, "Text").unwrap())
                .unwrap()
        ) != Some(NodeKind::Comment)
    );
    // Non-Item VectorElement removed; the pre-existing Ingredient is untouched.
    let item = doc.child(values, "Item").unwrap();
    assert_eq!(element_names(&doc, item), vec!["Ingredient"]);
    assert_eq!(text_at(&doc, item, &["Ingredient"]).as_deref(), Some("pre"));
}

#[test]
fn format_document_emits_comment_for_hyphen_runs() {
    // Fixed C# defect: "A --- B" left `--` after the single Replace pass, so
    // CreateComment threw and the comment was lost (with a stale-comment risk).
    let xml = r#"<ModOps><ModOp GUID="1" Type="Replace" Path="/"><Asset><Template>T</Template><Values><InfoDescription>900001</InfoDescription></Values></Asset></ModOp></ModOps>"#;
    let mut doc = Document::parse(xml).unwrap();
    let property_names: HashSet<String> = ["InfoDescription"]
        .iter()
        .map(|s| (*s).to_owned())
        .collect();
    let translator: std::collections::HashMap<String, String> =
        [("900001".to_owned(), "A --- B".to_owned())]
            .into_iter()
            .collect();
    let report = format_document(&mut doc, true, &property_names, &translator).unwrap();
    assert_eq!(report.comments_inserted, 1);
    let (_, values) = asset_values(&doc);
    let info = doc.child(values, "InfoDescription").unwrap();
    let comment = doc.next_sibling(info).expect("comment after element");
    assert_eq!(doc.node_kind(comment), Some(NodeKind::Comment));
    assert_eq!(doc.comment(comment), Some(" A - B "));
}

#[test]
fn find_all_nodes_emits_unique_indexed_paths_and_ignores_whitespace() {
    let xml = r#"<ModOps><ModOp GUID="9" Type="Replace" Path="/"><Asset>
      <Template>Guildhouse</Template>
      <Values>
        <Standard><GUID>9</GUID><Name>n</Name></Standard>
        <Items>
          <Item>
            <Value attr="x">one</Value>
            <VectorElement>v1</VectorElement>
          </Item>
          <Item>
            <Value>two</Value>
            <VectorElement>v2</VectorElement>
          </Item>
        </Items>
      </Values>
      <BaseAssetGUID>base-1</BaseAssetGUID>
    </Asset></ModOp></ModOps>"#;
    let doc = Document::parse(xml).unwrap();
    let root = doc.root_element().unwrap();
    let asset = doc
        .descendants(root)
        .find(|&node| doc.name(node) == Some("Asset"))
        .unwrap();
    let paths = find_all_nodes(&doc, asset);
    // Fixed C# defect: the original findAllNodes re-selected all same-name
    // siblings each recursion, so each of these paths was emitted twice. The
    // port emits every legitimate indexed path exactly once. Whitespace-only
    // text is ignored (the C# DOM had no whitespace nodes).
    let expected = vec![
        "Asset/Template",
        "Asset/Values/Standard/GUID",
        "Asset/Values/Standard/Name",
        "Asset/Values/Items/Item/Value",
        "Asset/Values/Items/Item/VectorElement",
        "Asset/Values/Items/Item[2]/Value",
        "Asset/Values/Items/Item[2]/VectorElement",
        "Asset/BaseAssetGUID",
    ];
    assert_eq!(paths, expected);

    // An asset with no children yields no paths.
    let empty_doc = Document::parse("<Asset></Asset>").unwrap();
    let empty_root = empty_doc.root_element().unwrap();
    assert!(find_all_nodes(&empty_doc, empty_root).is_empty());
}

#[test]
fn fix_file_creates_missing_paths_skips_base_asset_guid_and_removes_item_vectors() {
    let fix_xml = r#"<ModOps><ModOp GUID="9" Type="Replace" Path="/"><Asset>
      <Template>Guildhouse</Template>
      <Values>
        <Standard><GUID>9</GUID><Name>n</Name></Standard>
        <Items>
          <Item>
            <Value attr="x">one</Value>
            <VectorElement>v1</VectorElement>
          </Item>
          <Item>
            <Value>two</Value>
            <VectorElement>v2</VectorElement>
          </Item>
        </Items>
      </Values>
      <BaseAssetGUID>base-1</BaseAssetGUID>
    </Asset></ModOp></ModOps>"#;
    let base_xml = r#"<ModOps><ModOp GUID="0" Type="Replace" Path="/"><Asset>
      <Template>Guildhouse</Template>
      <Values>
        <Standard><GUID>0</GUID><Name>old</Name></Standard>
        <Items>
          <Item><Value stale="1">stale</Value></Item>
        </Items>
      </Values>
    </Asset></ModOp></ModOps>"#;
    let mut base = Document::parse(base_xml).unwrap();
    let fix = Document::parse(fix_xml).unwrap();
    let report = fix_file(&mut base, &fix).unwrap();
    // Unique paths after the findAllNodes fix (the C# recursion would have
    // produced 12 entries here by repeating both Item groups).
    assert_eq!(report.paths, 8);
    assert_eq!(report.paths_skipped, 1); // BaseAssetGUID
    assert_eq!(report.paths_created, 3); // Item/VectorElement, Item[2], Item[2]/VectorElement
    assert_eq!(report.replacements, 7);
    assert_eq!(report.vector_elements_removed, 2);
    assert!(report.guid_attribute_updated);
    assert!(report.warnings.is_empty(), "{:?}", report.warnings);

    assert_eq!(modop_guid(&base), "9");
    let (_, values) = asset_values(&base);
    assert_eq!(
        text_at(&base, values, &["Standard", "GUID"]).as_deref(),
        Some("9")
    );
    assert_eq!(
        text_at(&base, values, &["Standard", "Name"]).as_deref(),
        Some("n")
    );
    let items: Vec<NodeId> = base
        .children_named(at(&base, values, &["Items"]).unwrap(), "Item")
        .collect();
    assert_eq!(items.len(), 2);
    assert_eq!(element_names(&base, items[0]), vec!["Value"]);
    assert_eq!(element_names(&base, items[1]), vec!["Value"]);
    assert_eq!(text_at(&base, items[0], &["Value"]).as_deref(), Some("one"));
    assert_eq!(text_at(&base, items[1], &["Value"]).as_deref(), Some("two"));
    assert!(
        base.attrs(base.child(items[0], "Value").unwrap())
            .is_empty()
    );
    assert!(!has_descendant_named(&base, "BaseAssetGUID"));
    assert!(!has_descendant_named(&base, "VectorElement"));

    // Structural mismatches are reported, never panicked.
    let mut empty_base = Document::parse("<ModOps></ModOps>").unwrap();
    let report = fix_file(&mut empty_base, &fix).unwrap();
    assert!(!report.warnings.is_empty());
    let mut base_without_modop = Document::parse("<ModOps><Other /></ModOps>").unwrap();
    let report = fix_file(&mut base_without_modop, &fix).unwrap();
    assert!(!report.warnings.is_empty());
}

#[test]
fn fix_file_drops_attributes_and_copies_only_inner_text() {
    let fix_xml = r#"<ModOps><ModOp GUID="9" Type="Replace" Path="/"><Asset><Template>T</Template><Values>
      <Keep attr="a">text</Keep>
      <Gone><Child><Deep attr="x">final</Deep></Child></Gone>
    </Values></Asset></ModOp></ModOps>"#;
    let base_xml = r#"<ModOps><ModOp GUID="0" Type="Replace" Path="/"><Asset><Template>T</Template><Values>
      <Keep attr="old">old</Keep>
    </Values></Asset></ModOp></ModOps>"#;
    let mut base = Document::parse(base_xml).unwrap();
    let fix = Document::parse(fix_xml).unwrap();
    let report = fix_file(&mut base, &fix).unwrap();
    assert_eq!(report.paths, 3);
    assert_eq!(report.replacements, 3);
    let (_, values) = asset_values(&base);
    let keep = base.child(values, "Keep").unwrap();
    assert!(base.attrs(keep).is_empty());
    assert_eq!(base.text_content(keep).as_deref(), Some("text"));
    assert_eq!(
        text_at(&base, values, &["Gone", "Child", "Deep"]).as_deref(),
        Some("final")
    );
    let deep = at(&base, values, &["Gone", "Child", "Deep"]).unwrap();
    assert!(base.attrs(deep).is_empty());
}

#[test]
fn fix_file_materializes_indexed_siblings_behind_textless_earlier_siblings() {
    // Fixed C# defect: Item[3]/Value on a base with one Item used to create a
    // single new Item (selected by [last()]) and then fail to find Item[3], so
    // "three" was silently lost. The port creates siblings up to ordinal 3.
    let fix_xml = r#"<ModOps><ModOp GUID="9" Type="Replace" Path="/"><Asset><Template>T</Template><Values>
      <Standard><GUID>9</GUID><Name>n</Name></Standard>
      <Items>
        <Item><Empty /></Item>
        <Item><Empty /></Item>
        <Item><Value>three</Value></Item>
      </Items>
    </Values></Asset></ModOp></ModOps>"#;
    let base_xml = r#"<ModOps><ModOp GUID="0" Type="Replace" Path="/"><Asset><Template>T</Template><Values>
      <Standard><GUID>0</GUID><Name>old_name</Name></Standard>
      <Items><Item><Value>old</Value></Item></Items>
    </Values></Asset></ModOp></ModOps>"#;
    let mut base = Document::parse(base_xml).unwrap();
    let fix = Document::parse(fix_xml).unwrap();
    let report = fix_file(&mut base, &fix).unwrap();
    // Only Template, Standard/GUID, Standard/Name and Item[3]/Value have text
    // leaves; the two earlier Items have none.
    assert_eq!(report.paths, 4);
    assert_eq!(report.paths_created, 1);
    assert_eq!(report.replacements, 4);
    assert!(report.warnings.is_empty(), "{:?}", report.warnings);
    assert_eq!(modop_guid(&base), "9");

    let (_, values) = asset_values(&base);
    assert_eq!(
        text_at(&base, values, &["Standard", "GUID"]).as_deref(),
        Some("9")
    );
    let items: Vec<NodeId> = base
        .children_named(at(&base, values, &["Items"]).unwrap(), "Item")
        .collect();
    assert_eq!(items.len(), 3);
    assert_eq!(text_at(&base, items[0], &["Value"]).as_deref(), Some("old"));
    assert_eq!(base.children(items[1]).count(), 0);
    assert_eq!(
        text_at(&base, items[2], &["Value"]).as_deref(),
        Some("three")
    );
}

#[test]
fn fix_file_takes_modop_guid_from_direct_standard_not_nested_standard() {
    // Fixed C# defect: `//Standard/GUID` could hit the nested Standard first
    // and set the ModOp GUID to WRONG.
    let base_xml = r#"<ModOps><ModOp GUID="0" Type="Replace" Path="/"><Asset><Template>T</Template><Values>
      <Noise><Standard><GUID>WRONG</GUID></Standard></Noise>
      <Standard><GUID>0</GUID><Name>old</Name></Standard>
    </Values></Asset></ModOp></ModOps>"#;
    let fix_xml = r#"<ModOps><ModOp GUID="9" Type="Replace" Path="/"><Asset><Template>T</Template><Values>
      <Standard><GUID>9</GUID><Name>n</Name></Standard>
    </Values></Asset></ModOp></ModOps>"#;
    let mut base = Document::parse(base_xml).unwrap();
    let fix = Document::parse(fix_xml).unwrap();
    let report = fix_file(&mut base, &fix).unwrap();
    assert!(report.guid_attribute_updated);
    assert!(report.warnings.is_empty(), "{:?}", report.warnings);
    assert_eq!(modop_guid(&base), "9");
    let (_, values) = asset_values(&base);
    assert_eq!(
        text_at(&base, values, &["Standard", "GUID"]).as_deref(),
        Some("9")
    );
    assert_eq!(
        text_at(&base, values, &["Noise", "Standard", "GUID"]).as_deref(),
        Some("WRONG")
    );
}

// ---------------------------------------------------------------------------
// formatXML: comments, sanitization, serialization
// ---------------------------------------------------------------------------

#[test]
fn comment_sanitizer_follows_the_csharp_regex_and_character_rules() {
    // (1) Hyphen runs collapse, `!` is removed, result is space-wrapped.
    assert_eq!(sanitize_comment_text("Hello -- World!"), " Hello - World ");
    // (2) Windows Path.GetInvalidFileNameChars() -> `_`, `!` removed.
    assert_eq!(
        sanitize_comment_text("A \"quote\" / path? | star * -- bang!"),
        " A _quote_ _ path_ _ star _ - bang "
    );
    // (3) Characters outside U+0020..U+00FF are removed; Latin-1 is kept.
    assert_eq!(sanitize_comment_text("a\u{6f22}\u{5b57}b"), " ab ");
    assert_eq!(
        sanitize_comment_text("Gr\u{fc}\u{df}e"),
        " Gr\u{fc}\u{df}e "
    );
    // (4) Fixed C# defect: a run of three or more hyphens used to leave `--`
    // after one pass, making the comment illegal. All runs now collapse.
    assert_eq!(sanitize_comment_text("---"), " - ");
    assert_eq!(sanitize_comment_text("a----b"), " a-b ");
    // (5) 128-character limit + "..." and space wrapping; exactly 128 has no ellipsis.
    let exactly_128 = "y".repeat(128);
    assert_eq!(
        sanitize_comment_text(&exactly_128),
        format!(" {exactly_128} ")
    );
    let longer = "z".repeat(140);
    assert_eq!(
        sanitize_comment_text(&longer),
        format!(" {}... ", "z".repeat(128))
    );
    // (6) Control characters are invalid filename chars, so they become `_`
    // instead of being stripped by the regex (C# replaces before the regex).
    assert_eq!(sanitize_comment_text("a\tb\nc"), " a_b_c ");
}

#[test]
fn comments_use_translations_and_skip_short_names_in_the_pipeline() {
    let fixture = Fixture::new();
    let mut options = fixture.options(&["Guildhouse"]);
    options.comments = true;
    let summary = run_legacy_split(&options).unwrap();
    // 1001: InfoDescription 900001 -> "Hello -- World!".
    // 1003: InfoDescription 900003 -> "abcd" (4 chars, inserted).
    // 1004 and the other assets have no translatable property elements.
    assert_eq!(summary.comments_inserted, 2);
    let out = fixture.out();

    let text_1001 = fs::read_to_string(out.join("1001 [guild_origin].xml")).unwrap();
    assert!(
        text_1001.contains(
            "<InfoDescription>900001</InfoDescription>\r\n          <!-- Hello - World -->"
        ),
        "{text_1001}"
    );
    let text_1002 = fs::read_to_string(out.join("1002 [Bad_Name_Test_].xml")).unwrap();
    // Translation "abc" has length 3 and is skipped (`<= 3`).
    assert!(!text_1002.contains("<!--"), "{text_1002}");
    assert!(text_1002.contains("<InfoDescription>900002</InfoDescription>"));
    let text_1003 = fs::read_to_string(out.join("1003 [1003].xml")).unwrap();
    assert!(text_1003.contains("<!-- abcd -->"), "{text_1003}");
    // Without -c there are no comments at all.
    let fixture2 = Fixture::new();
    let summary = run_legacy_split(&fixture2.options(&["Guildhouse"])).unwrap();
    assert_eq!(summary.comments_inserted, 0);
    let plain = fs::read_to_string(fixture2.out().join("1001 [guild_origin].xml")).unwrap();
    assert!(!plain.contains("<!--"));
}

#[test]
fn serialization_reproduces_net_xmldocument_save_formatting() {
    let fixture = Fixture::new();
    let options = fixture.options(&["SerializationSample"]);
    let summary = run_legacy_split(&options).unwrap();
    assert_eq!(summary.extracted_top_level, 1);
    assert_eq!(summary.merged_template_assets, 0);
    assert_eq!(summary.formatted_files, 1);
    let actual = fs::read_to_string(fixture.out().join("6006 [ser].xml")).unwrap();
    let expected_lf = r#"<ModOps>
  <ModOp GUID="6006" Type="Replace" Path="/">
    <Asset>
      <Template>SerializationSample</Template>
      <Values>
        <Standard>
          <GUID>6006</GUID>
          <Name>ser</Name>
        </Standard>
        <Flags>
          <ExplicitEmpty />
          <SelfClosing />
          <Mixed>text <Bold>bold</Bold> tail</Mixed>
          <InlineComment>x<!-- note -->y</InlineComment>
          <Quoted attr="a&amp;b&quot;c">v</Quoted>
          <CData><![CDATA[cd <data>]]></CData>
          <Block>
            <!-- kept -->
          </Block>
        </Flags>
      </Values>
    </Asset>
  </ModOp>
</ModOps>"#;
    let expected = expected_lf.replace('\n', "\r\n");
    assert_eq!(actual, expected);
    assert!(!actual.contains("<?xml"));
    assert!(actual.ends_with("</ModOps>"));
    assert!(!actual.ends_with('\n'));
    // The XML declaration from assets.xml is not carried into split files.
    assert_eq!(
        serialize_legacy_document(&Document::parse("<a />").unwrap()),
        "<a />"
    );
}

// ---------------------------------------------------------------------------
// -t, -y and path safety
// ---------------------------------------------------------------------------

#[test]
fn template_folders_move_formatted_files_but_not_base_asset_guid_files() {
    let fixture = Fixture::new();
    let mut options = fixture.options(&["Guildhouse"]);
    options.template_folders = true;
    // Also enable -f: the fixed derived asset is a top-level file and is
    // moved into its inherited template folder, while the raw derived file in
    // BaseAssetGUID/ keeps its location.
    options.fix = true;
    let summary = run_legacy_split(&options).unwrap();
    assert_eq!(summary.formatted_files, 8);
    assert_eq!(summary.template_folder_moves, 8);
    assert_eq!(summary.fixed_dependencies, 1);
    assert_eq!(summary.ingredients_added, 15);
    let out = fixture.out();
    assert!(xml_files_in(&out).is_empty());
    assert_eq!(
        xml_files_in(&out.join("Guildhouse")),
        sorted(vec![
            "1001 [guild_origin].xml".to_owned(),
            "1002 [Bad_Name_Test_].xml".to_owned(),
            "1003 [1003].xml".to_owned(),
            "1004 [Localized Building].xml".to_owned(),
            "1010 [africa].xml".to_owned(),
            "1020 [default_cost].xml".to_owned(),
            "2002 [derived].xml".to_owned(),
        ])
    );
    assert_eq!(
        xml_files_in(&out.join("GuildhouseItem")),
        vec!["4004 [guild_item].xml".to_owned()]
    );
    // BaseAssetGUID files keep their location (C# FileList(out) is not recursive).
    assert_eq!(
        xml_files_in(&out.join("BaseAssetGUID")),
        vec!["2002 [derived].xml".to_owned()]
    );
    // The moved file is the formatted one (no VectorElements, Ingredients added).
    let moved = parse_path(&out.join("Guildhouse").join("1001 [guild_origin].xml"));
    assert!(!has_descendant_named(&moved, "VectorElement"));
    assert_eq!(
        text_at(
            &moved,
            asset_values(&moved).1,
            &["Building", "Cost", "Costs", "Item", "Ingredient"]
        )
        .as_deref(),
        Some("1010017")
    );
}

#[test]
fn template_folder_names_cannot_escape_or_use_reserved_names() {
    // Template "../../escape" (containing the list entry "Evil") would let the
    // legacy File.Move escape <out>; the port returns an error and writes
    // nothing outside.
    let fixture = Fixture::new();
    let mut options = fixture.options(&["Evil"]);
    options.template_folders = true;
    let error = run_legacy_split(&options).unwrap_err();
    assert!(
        matches!(error, LegacySplitError::UnsafeTemplateFolder(ref name) if name == "Evil/../../escape"),
        "{error:?}"
    );
    let out = fixture.out();
    // formatXML saved the file before -t failed; nothing exists outside <out>.
    let mut found_outside = Vec::new();
    for entry in fs::read_dir(fixture._temp.path()).unwrap() {
        let path = entry.unwrap().path();
        if path != out && path != fixture.root {
            found_outside.push(path);
        }
    }
    assert!(
        found_outside.is_empty(),
        "files escaped <out>: {found_outside:?}"
    );
    assert!(!fixture._temp.path().join("escape").exists());
    assert!(!fixture._temp.path().join("Evil").exists());

    // Windows reserved device names are rejected as template folders too.
    let fixture = Fixture::new();
    let mut options = fixture.options(&["CON"]);
    options.template_folders = true;
    let error = run_legacy_split(&options).unwrap_err();
    assert!(
        matches!(error, LegacySplitError::UnsafeTemplateFolder(ref name) if name == "CON"),
        "{error:?}"
    );
    assert!(!fixture.out().join("CON").exists());

    // A template-less asset (-g) is left in place with a warning, not a panic.
    let fixture = Fixture::new();
    let mut options = fixture.options(&["Guildhouse"]);
    options.guid_only = Some("7007".to_owned());
    options.template_folders = true;
    let summary = run_legacy_split(&options).unwrap();
    assert_eq!(summary.template_folder_moves, 0);
    assert!(
        summary
            .warnings
            .iter()
            .any(|w| w.contains("//Asset/Template is missing")),
        "{:?}",
        summary.warnings
    );
    assert!(fixture.out().join("7007 [template_less].xml").is_file());
    assert!(!has_descendant_named(
        &parse_path(&fixture.out().join("7007 [template_less].xml")),
        "Template"
    ));
}

#[test]
fn overwrite_policy_replaces_only_when_requested_and_output_root_is_validated() {
    let fixture = Fixture::new();
    let out = fixture.out();
    fs::create_dir_all(&out).unwrap();
    fs::write(out.join("stale.txt"), "keep me").unwrap();

    // Default policy: non-empty output is an error and nothing is touched.
    let error = run_legacy_split(&fixture.options(&["Guildhouse"])).unwrap_err();
    assert!(
        matches!(error, LegacySplitError::OutputNotEmpty(_)),
        "{error:?}"
    );
    assert!(out.join("stale.txt").is_file());
    assert!(xml_files_in(&out).is_empty());

    // -y / ReplaceOutputRoot deletes the old folder and extracts normally.
    let mut options = fixture.options(&["Guildhouse"]);
    options.overwrite = OverwritePolicy::ReplaceOutputRoot;
    let summary = run_legacy_split(&options).unwrap();
    assert!(summary.output_root_replaced);
    assert!(!out.join("stale.txt").exists());
    assert_eq!(summary.extracted_top_level, 7);

    // An output root that contains the source files is refused before delete.
    let fixture = Fixture::new();
    let assets_before = fs::read(&fixture.assets).unwrap();
    let mut options = LegacySplitOptions::new(fixture.source(), fixture._temp.path().to_path_buf());
    options.overwrite = OverwritePolicy::ReplaceOutputRoot;
    let error = run_legacy_split(&options).unwrap_err();
    assert!(
        matches!(error, LegacySplitError::UnsafeOutputRoot(_)),
        "{error:?}"
    );
    assert!(fixture.assets.is_file());
    assert!(fixture.templates.is_file());
    assert_eq!(fs::read(&fixture.assets).unwrap(), assets_before);
    assert!(!fixture._temp.path().join("out").exists());

    // Output inside the source folder is allowed as long as it does not
    // contain any source file (it is a child, not an ancestor).
    let inside = fixture.root.join("out");
    let validated = validate_output_root(&inside, &fixture.source()).unwrap();
    assert!(validated.ends_with("out"));

    // Filesystem roots, the working directory and its ancestors are refused.
    for bad in [Path::new("/"), Path::new(".")] {
        let error = validate_output_root(bad, &fixture.source()).unwrap_err();
        assert!(
            matches!(error, LegacySplitError::UnsafeOutputRoot(_)),
            "{bad:?}: {error:?}"
        );
    }
    // An output path that exists as a regular file is refused.
    let file_as_out = fixture._temp.path().join("not-a-folder");
    fs::write(&file_as_out, "x").unwrap();
    assert!(matches!(
        validate_output_root(&file_as_out, &fixture.source()),
        Err(LegacySplitError::UnsafeOutputRoot(_))
    ));

    // Missing/custom template lists produce explicit errors before deletion.
    let fixture = Fixture::new();
    let mut options = fixture.options(&["Guildhouse"]);
    options.templates = TemplateList::File(fixture._temp.path().join("missing.txt"));
    let error = run_legacy_split(&options).unwrap_err();
    assert!(
        matches!(error, LegacySplitError::MissingTemplateList(_)),
        "{error:?}"
    );
    assert!(!fixture.out().exists());

    let mut options = fixture.options(&["Guildhouse"]);
    options.source.assets = fixture._temp.path().join("missing_assets.xml");
    let error = run_legacy_split(&options).unwrap_err();
    assert!(
        matches!(error, LegacySplitError::MissingSource(_)),
        "{error:?}"
    );
}

// ---------------------------------------------------------------------------
// Modtool mode (-m)
// ---------------------------------------------------------------------------

fn modtool_fixture() -> (Fixture, ModToolTargets) {
    let fixture = Fixture::new();
    let targets = ModToolTargets {
        sibling_root: fixture._temp.path().join("EditorFiles"),
        collection_path: fixture._temp.path().join("bin/collection.xml"),
    };
    (fixture, targets)
}

const MODTOOL_TEMPLATES: [&str; 10] = [
    "RewardPool",
    "ProductionChain",
    "RewardItemPool",
    "ItemEffectTargetPool",
    "PopulationLevel7",
    "ResidenceBuilding7_Colony",
    "Region",
    "Trigger",
    "FeatureUnlock",
    "Product",
];

#[test]
fn modtool_mode_copies_special_templates_and_accumulates_collection() {
    let (fixture, targets) = modtool_fixture();
    let mut options = fixture.options(&MODTOOL_TEMPLATES);
    options.modtool = Some(targets.clone());
    let summary = run_legacy_split(&options).unwrap();
    // 5001..5009 (9), Product 5010, ProductList 6007, BaseAssetGUID 2002.
    assert_eq!(summary.assets_matched, 12);
    assert_eq!(summary.extracted_top_level, 11);
    assert_eq!(summary.extracted_base_asset, 1);
    assert_eq!(summary.merged_template_assets, 1);
    assert_eq!(summary.formatted_files, 11);
    assert_eq!(summary.template_folder_moves, 0);
    assert_eq!(summary.collection_modops, 11);
    assert_eq!(summary.sibling_folder_writes, 12);
    assert_eq!(summary.fixed_dependencies, 0);
    // Product 5010 (merged; its Item VectorElement is removed by FixFile) and
    // ItemEffectTargetPool 5004 (only formatXML removes its VectorElement).
    assert_eq!(summary.ingredients_added, 2);
    assert_eq!(summary.vector_elements_removed, 1);

    let editor = targets.sibling_root.clone();
    let expected_folders = [
        ("RewardPool", "5001 [reward_pool].xml"),
        ("ProductionChain", "5002 [production_chain].xml"),
        ("RewardItemPool", "5003 [reward_item_pool].xml"),
        ("_lEffects", "5004 [effect_pool].xml"),
        ("PopulationLevel7", "5005 [population_level].xml"),
        ("PopulationLevel7/org", "5005 [population_level].xml"),
        ("_lResidents", "5006 [residence_colony].xml"),
        ("_lResidents/org", "5006 [residence_colony].xml"),
        ("_lRegion", "5007 [region_asset].xml"),
        ("_lRegion/org", "5007 [region_asset].xml"),
        ("Trigger", "5008 [trigger_asset].xml"),
        ("FeatureUnlock", "5009 [feature_asset].xml"),
    ];
    for (folder, file) in expected_folders {
        let path = editor.join(folder).join(file);
        assert!(path.is_file(), "missing sibling copy {}", path.display());
    }
    // Ordinary templates and the BaseAssetGUID asset get no sibling copies.
    assert!(!editor.join("Product").exists());
    assert!(!editor.join("BaseAssetGUID").exists());
    assert!(
        !editor
            .join("RewardPool")
            .join("5002 [production_chain].xml")
            .exists()
    );

    // The sibling copy made during extraction is the pre-format document:
    // it still has the Item VectorElement and no Ingredient. The top-level
    // copy was formatted afterwards (VectorElement gone, Ingredient added).
    let sibling_raw = parse_path(&editor.join("_lEffects").join("5004 [effect_pool].xml"));
    let (_, sibling_values) = asset_values(&sibling_raw);
    assert!(has_descendant_named(&sibling_raw, "VectorElement"));
    assert!(
        at(
            &sibling_raw,
            sibling_values,
            &["Cost", "Costs", "Item", "Ingredient"]
        )
        .is_none()
    );

    let out = fixture.out();
    let top_formatted = parse_path(&out.join("5004 [effect_pool].xml"));
    let (_, top_values) = asset_values(&top_formatted);
    assert!(!has_descendant_named(&top_formatted, "VectorElement"));
    assert_eq!(
        text_at(
            &top_formatted,
            top_values,
            &["Cost", "Costs", "Item", "Ingredient"]
        )
        .as_deref(),
        Some("1010017")
    );
    assert_eq!(
        xml_files_in(&out.join("BaseAssetGUID")),
        vec!["2002 [derived].xml".to_owned()]
    );

    // collection.xml: one ModOp per formatted top-level file, imported after
    // formatting, in sorted filename order.
    let collection_path = targets.collection_path.clone();
    assert!(collection_path.is_file());
    let collection_text = fs::read_to_string(&collection_path).unwrap();
    assert!(
        collection_text.starts_with("<ModOps>\r\n  <ModOp "),
        "{collection_text:.80}"
    );
    let collection = parse_path(&collection_path);
    let root = collection.root_element().unwrap();
    let modops: Vec<NodeId> = collection.children_named(root, "ModOp").collect();
    assert_eq!(modops.len(), 11);
    let guids: Vec<String> = modops
        .iter()
        .map(|modop| collection.attr(*modop, "GUID").unwrap().into_owned())
        .collect();
    assert_eq!(
        guids,
        [
            "5001", "5002", "5003", "5004", "5005", "5006", "5007", "5008", "5009", "5010", "6007"
        ]
        .into_iter()
        .map(str::to_owned)
        .collect::<Vec<String>>()
    );
    for modop in &modops {
        let guid = collection.attr(*modop, "GUID").unwrap().into_owned();
        let has_vector = {
            let mut stack = vec![*modop];
            let mut found = false;
            while let Some(node) = stack.pop() {
                if collection.name(node) == Some("VectorElement") {
                    found = true;
                }
                stack.extend(collection.children(node));
            }
            found
        };
        assert!(
            !has_vector,
            "collection ModOp {guid} still contains a VectorElement"
        );
    }
    // 5004 and 5010 gained Ingredients; the collection holds the formatted
    // ModOps, not the raw sibling copies.
    assert_eq!(
        collection_text
            .matches("<Ingredient>1010017</Ingredient>")
            .count(),
        2
    );
}

#[test]
fn guid_mode_collection_skips_sibling_copies_but_collects_the_formatted_modop() {
    let (fixture, targets) = modtool_fixture();
    let mut options = fixture.options(&["Guildhouse"]);
    options.guid_only = Some("5001".to_owned());
    options.modtool = Some(targets.clone());
    let summary = run_legacy_split(&options).unwrap();
    assert_eq!(summary.assets_scanned, 0);
    assert_eq!(summary.assets_matched, 1);
    assert_eq!(summary.extracted_top_level, 1);
    assert_eq!(summary.formatted_files, 1);
    assert_eq!(summary.collection_modops, 1);
    // -g never calls xmlSaveToFolders, even when -m is active.
    assert_eq!(summary.sibling_folder_writes, 0);
    assert!(!targets.sibling_root.join("RewardPool").exists());
    assert!(fixture.out().join("5001 [reward_pool].xml").is_file());
    let collection = parse_path(&targets.collection_path);
    let root = collection.root_element().unwrap();
    assert_eq!(collection.children_named(root, "ModOp").count(), 1);
}

#[test]
fn modtool_mode_with_template_folders_still_accumulates_collection() {
    let (fixture, targets) = modtool_fixture();
    let mut options = fixture.options(&["RewardPool", "Product"]);
    options.modtool = Some(targets.clone());
    options.template_folders = true;
    let summary = run_legacy_split(&options).unwrap();
    // RewardPool 5001; Product 5010; ProductionChain 5002 and ProductList 6007
    // (both contain "Product"); BaseAssetGUID 2002 is selected but not
    // top-level.
    assert_eq!(summary.assets_matched, 5);
    assert_eq!(summary.extracted_top_level, 4);
    assert_eq!(summary.extracted_base_asset, 1);
    assert_eq!(summary.merged_template_assets, 1); // 5010 Product
    assert_eq!(summary.formatted_files, 4);
    assert_eq!(summary.template_folder_moves, 4);
    assert_eq!(summary.collection_modops, 4);
    assert_eq!(summary.sibling_folder_writes, 2); // 5001, 5002

    let out = fixture.out();
    // All formatted top-level files were moved after being collected.
    assert!(xml_files_in(&out).is_empty());
    assert_eq!(
        xml_files_in(&out.join("RewardPool")),
        vec!["5001 [reward_pool].xml".to_owned()]
    );
    assert_eq!(
        xml_files_in(&out.join("ProductionChain")),
        vec!["5002 [production_chain].xml".to_owned()]
    );
    assert_eq!(
        xml_files_in(&out.join("Product")),
        vec!["5010 [product].xml".to_owned()]
    );
    assert_eq!(
        xml_files_in(&out.join("ProductList")),
        vec!["6007 [product_list].xml".to_owned()]
    );
    // The sibling copies are separate (pre-format) files under sibling_root.
    assert!(
        targets
            .sibling_root
            .join("RewardPool")
            .join("5001 [reward_pool].xml")
            .is_file()
    );
    assert!(
        targets
            .sibling_root
            .join("ProductionChain")
            .join("5002 [production_chain].xml")
            .is_file()
    );
    assert_eq!(
        xml_files_in(&out.join("BaseAssetGUID")),
        vec!["2002 [derived].xml".to_owned()]
    );

    // Collection still holds the four formatted ModOps, including moved files,
    // and does not include the BaseAssetGUID-only asset.
    let collection = parse_path(&targets.collection_path);
    let root = collection.root_element().unwrap();
    let guids: Vec<String> = collection
        .children_named(root, "ModOp")
        .map(|modop| collection.attr(modop, "GUID").unwrap().into_owned())
        .collect();
    assert_eq!(
        guids,
        vec!["5001", "5002", "5010", "6007"]
            .into_iter()
            .map(str::to_owned)
            .collect::<Vec<String>>()
    );
}

#[test]
fn modtool_mode_honors_custom_u_template_list() {
    // Fixed C# defect: -m used to ignore -u:file and always read the resource
    // list. from_legacy_args now keeps the custom list in modtool mode.
    let (fixture, targets) = modtool_fixture();
    let list_path = fixture._temp.path().join("custom_templates.txt");
    fs::write(&list_path, "RewardPool\nProduct\n").unwrap();
    let args: Vec<String> = [
        fixture.root.to_string_lossy().into_owned(),
        fixture.out().to_string_lossy().into_owned(),
        "english".to_owned(),
        "-m".to_owned(),
        format!("-u:{}", list_path.display()),
    ]
    .to_vec();
    let options = LegacySplitOptions::from_legacy_args(&args, Some(targets.clone())).unwrap();
    assert_eq!(options.templates, TemplateList::File(list_path));
    assert!(options.modtool.is_some());
    let summary = run_legacy_split(&options).unwrap();
    // RewardPool 5001; Product 5010; ProductionChain 5002 and ProductList 6007
    // (substring "Product"); BaseAssetGUID 2002.
    assert_eq!(summary.assets_matched, 5);
    assert_eq!(summary.extracted_top_level, 4);
    assert_eq!(summary.extracted_base_asset, 1);
    assert_eq!(summary.merged_template_assets, 1);
    assert_eq!(summary.formatted_files, 4);
    assert_eq!(summary.collection_modops, 4);
    assert_eq!(summary.sibling_folder_writes, 2); // 5001 RewardPool, 5002 ProductionChain
    assert!(summary.warnings.is_empty(), "{:?}", summary.warnings);

    let collection = parse_path(&targets.collection_path);
    let root = collection.root_element().unwrap();
    let guids: Vec<String> = collection
        .children_named(root, "ModOp")
        .map(|modop| collection.attr(modop, "GUID").unwrap().into_owned())
        .collect();
    assert_eq!(
        guids,
        vec!["5001", "5002", "5010", "6007"]
            .into_iter()
            .map(str::to_owned)
            .collect::<Vec<String>>()
    );
    assert!(
        targets
            .sibling_root
            .join("RewardPool")
            .join("5001 [reward_pool].xml")
            .is_file()
    );
    assert!(
        targets
            .sibling_root
            .join("ProductionChain")
            .join("5002 [production_chain].xml")
            .is_file()
    );
}

#[test]
fn modtool_target_validation_rejects_roots_and_non_files() {
    let fixture = Fixture::new();
    let mut options = fixture.options(&["Product"]);
    options.modtool = Some(ModToolTargets {
        sibling_root: PathBuf::from("/"),
        collection_path: fixture._temp.path().join("collection.xml"),
    });
    let error = run_legacy_split(&options).unwrap_err();
    assert!(
        matches!(error, LegacySplitError::UnsafeOutputRoot(_)),
        "{error:?}"
    );

    let mut options = fixture.options(&["Product"]);
    options.modtool = Some(ModToolTargets {
        sibling_root: fixture._temp.path().join("EditorFiles"),
        collection_path: fixture._temp.path().join("some-dir"),
    });
    fs::create_dir_all(fixture._temp.path().join("some-dir")).unwrap();
    let error = run_legacy_split(&options).unwrap_err();
    assert!(
        matches!(error, LegacySplitError::UnsafePath(_)),
        "{error:?}"
    );
}

// ---------------------------------------------------------------------------
// Graceful handling of incomplete inputs
// ---------------------------------------------------------------------------

#[test]
fn incomplete_template_and_values_are_handled_without_panics() {
    // Asset in the fixlist whose template no longer exists in templates.xml:
    // the C# code crashed on a missing //Template[Name=...]/Properties; the
    // port rebuilds from defaults + asset values and records a warning.
    let fixture = Fixture::new();
    fs::write(&fixture.templates, "<Templates></Templates>").unwrap();
    let summary = run_legacy_split(&fixture.options(&["Guildhouse"])).unwrap();
    assert!(
        summary
            .warnings
            .iter()
            .any(|warning| warning.contains("not found in templates.xml")),
        "{:?}",
        summary.warnings
    );
    assert_eq!(summary.merged_template_assets, 7);
    let doc = parse_path(&fixture.out().join("1001 [guild_origin].xml"));
    let (_, values) = asset_values(&doc);
    assert_eq!(
        text_at(&doc, values, &["Standard", "GUID"]).as_deref(),
        Some("1001")
    );
    assert_eq!(
        text_at(&doc, values, &["Foo", "Bar"]).as_deref(),
        Some("original-bar")
    );
    assert!(!has_descendant_named(&doc, "VectorElement"));

    // -g on an asset with no Template: merge and -t skip with warnings.
    let fixture = Fixture::new();
    let mut options = fixture.options(&["Guildhouse"]);
    options.guid_only = Some("7007".to_owned());
    options.template_folders = true;
    let summary = run_legacy_split(&options).unwrap();
    assert!(
        summary
            .warnings
            .iter()
            .any(|warning| warning.contains("template merge skipped")),
        "{:?}",
        summary.warnings
    );
    assert!(fixture.out().join("7007 [template_less].xml").is_file());
}

#[test]
fn legacy_help_and_empty_asset_documents_do_not_panic() {
    let fixture = Fixture::new();
    fs::write(&fixture.assets, "<AssetList></AssetList>").unwrap();
    let summary = run_legacy_split(&fixture.options(&["Guildhouse"])).unwrap();
    assert_eq!(summary.assets_scanned, 0);
    assert_eq!(summary.extracted_top_level, 0);
    assert!(fixture.out().join("BaseAssetGUID").is_dir());

    // A document without a root element fails cleanly (C# dereferenced null).
    let fixture = Fixture::new();
    fs::write(&fixture.assets, "not xml at all").unwrap();
    let error = run_legacy_split(&fixture.options(&["Guildhouse"])).unwrap_err();
    assert!(
        matches!(error, LegacySplitError::MissingRoot(_)),
        "{error:?}"
    );

    // A DTD is refused by the core parser and reported with the file path.
    let fixture = Fixture::new();
    fs::write(
        &fixture.assets,
        "<!DOCTYPE x [<!ENTITY e 'v'>]><AssetList/>",
    )
    .unwrap();
    let error = run_legacy_split(&fixture.options(&["Guildhouse"])).unwrap_err();
    assert!(
        matches!(error, LegacySplitError::XmlFile { .. }),
        "{error:?}"
    );
    let text = error_text(&error);
    assert!(text.contains("assets.xml"), "{text}");
}

// ---------------------------------------------------------------------------
// Real retail data (skipped gracefully when absent)
// ---------------------------------------------------------------------------

struct RealRetail {
    source: LocalSource,
    assets: PathBuf,
}

fn real_retail() -> Option<RealRetail> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let candidates = [
        (
            root.join("target/retail-current/data33/data/config/export/main/asset/assets.xml"),
            root.join("target/retail-current/data27/data/config/export/main/asset/templates.xml"),
            root.join("target/retail-current/data31/data/config/export/main/asset/properties.xml"),
            root.join("target/retail-current/data33/data/config/gui/texts_english.xml"),
        ),
        (
            root.join("target/retail-live/data/config/export/main/asset/assets.xml"),
            root.join("target/retail-live/data/config/export/main/asset/templates.xml"),
            root.join("target/retail-live/data/config/export/main/asset/properties.xml"),
            root.join("target/retail-live/data/config/gui/texts_english.xml"),
        ),
    ];
    for (assets, templates, properties, texts) in candidates {
        if assets.is_file() && templates.is_file() && properties.is_file() && texts.is_file() {
            return Some(RealRetail {
                source: LocalSource {
                    assets: assets.clone(),
                    templates,
                    properties,
                    texts: Some(texts),
                },
                assets,
            });
        }
    }
    None
}

#[test]
fn real_retail_selection_and_guid_base_fix_pipeline() {
    let Some(real) = real_retail() else {
        eprintln!(
            "skipping real retail legacy split test: target/retail-current / retail-live data not present"
        );
        return;
    };
    let assets = Document::parse_bytes(&fs::read(&real.assets).unwrap()).unwrap();

    // 1. Default bundled used_templates.txt on the live 96,102-asset document
    // (C# extract_assets selection, lines 690-695).
    let selection = scan_template_selection(&assets, &bundled_used_templates());
    assert_eq!(selection.assets_scanned, 96_102);
    assert_eq!(selection.matched, 11_684);
    assert_eq!(selection.matched_with_base_asset_guid, 556);
    assert_eq!(selection.matched_without_guid, 0);
    assert_eq!(
        selection.per_template.values().sum::<usize>(),
        selection.matched
    );
    // This retail archive relies on the BaseAssetGUID shortcut: all 556
    // BaseAssetGUID definitions have no direct Template and now report the
    // empty key. C#'s `//Template` descendant lookup misclassified 93 of them
    // (e.g. as "CharacterNotification", from a nested Template property); the
    // direct-child fix removes those bogus template names.
    assert_eq!(selection.per_template.get(""), Some(&556));
    assert!(!selection.per_template.contains_key("CharacterNotification"));

    // 2. -g:101260 -f -c with real templates/properties/texts_english:
    //    101260 is BaseAssetGUID=1010266; its base is a fixlist
    //    FreeAreaBuilding. Recursion extracts the base, the merge step rebuilds
    //    it, -f writes the fixed derived asset at the top level, formatXML
    //    strips VectorElements, adds Ingredients and localizes comments.
    let temp = tempdir().unwrap();
    let out = temp.path().join("out");
    let mut options = LegacySplitOptions::new(real.source.clone(), out.clone());
    options.comments = true;
    options.fix = true;
    options.guid_only = Some("101260".to_owned());
    let summary = run_legacy_split_with_document(&options, &assets).unwrap();

    assert_eq!(summary.assets_scanned, 0);
    assert_eq!(summary.assets_matched, 2); // derived + recursive base
    assert_eq!(summary.extracted_top_level, 1);
    assert_eq!(summary.extracted_base_asset, 1);
    assert_eq!(summary.dependency_bases_extracted, 0); // -g already recursed
    assert_eq!(summary.merged_template_assets, 1);
    assert_eq!(summary.fixed_dependencies, 1);
    assert_eq!(summary.formatted_files, 2);
    assert_eq!(summary.template_folder_moves, 0);
    assert_eq!(summary.collection_modops, 0);
    assert_eq!(summary.sibling_folder_writes, 0);
    // 28 localized property comments across the two real files (e.g.
    // InfoDescription 11143 -> "Produces goods.", DefaultSkinDescription
    // 23853 -> "The default appearance for this building.").
    assert_eq!(summary.comments_inserted, 28);
    assert!(summary.warnings.is_empty(), "{:?}", summary.warnings);

    // Display names come from real texts_english: 1010266 and 101260 both
    // translate to "Lumberjack's Hut" (apostrophe is a valid filename char).
    let base_name = "1010266 [Lumberjack's Hut].xml";
    let derived_name = "101260 [Lumberjack's Hut].xml";
    assert_eq!(
        xml_files_in(&out),
        sorted(vec![base_name.to_owned(), derived_name.to_owned()])
    );
    assert_eq!(
        xml_files_in(&out.join("BaseAssetGUID")),
        vec![derived_name.to_owned()]
    );

    // Base asset 1010266 rebuilt from template + defaults + values.
    let base_path = out.join(base_name);
    let base_text = fs::read_to_string(&base_path).unwrap();
    assert!(
        base_text.starts_with("<ModOps>\r\n  <ModOp GUID=\"1010266\" Type=\"Replace\" Path=\"/\">")
    );
    assert!(!base_text.contains("<?xml"));
    assert!(
        base_text.contains("<!-- Produces goods. -->"),
        "real -c localization comment missing"
    );
    assert!(!base_text.contains("VectorElement"));
    let base_doc = parse_path(&base_path);
    assert_eq!(modop_guid(&base_doc), "1010266");
    let (_, base_values) = asset_values(&base_doc);
    assert_eq!(
        text_at(&base_doc, base_values, &["Template"]).as_deref(),
        None
    );
    let base_asset = base_doc
        .child(
            base_doc
                .child(base_doc.root_element().unwrap(), "ModOp")
                .unwrap(),
            "Asset",
        )
        .unwrap();
    assert_eq!(
        text_at(&base_doc, base_asset, &["Template"]).as_deref(),
        Some("FreeAreaBuilding")
    );
    assert_eq!(
        text_at(&base_doc, base_values, &["Standard", "GUID"]).as_deref(),
        Some("1010266")
    );
    assert_eq!(
        text_at(&base_doc, base_values, &["Standard", "Name"]).as_deref(),
        Some("agriculture_05 (Timber Yard)")
    );
    // DefaultValues/Standard/Version filled by the properties merge.
    assert_eq!(
        text_at(&base_doc, base_values, &["Standard", "Version"]).as_deref(),
        Some("main")
    );
    // Template-only property retained, asset value overriding template value.
    assert_eq!(
        text_at(&base_doc, base_values, &["Building", "BuildingType"]).as_deref(),
        Some("Factory")
    );
    assert_eq!(
        text_at(&base_doc, base_values, &["Blocking", "DeletePropsRadius"]).as_deref(),
        Some("1")
    );
    assert_eq!(
        text_at(&base_doc, base_values, &["Building", "AssociatedRegions"]).as_deref(),
        Some("Moderate")
    );
    let base_items: Vec<NodeId> = base_doc
        .children_named(
            at(&base_doc, base_values, &["Cost", "Costs"]).unwrap(),
            "Item",
        )
        .collect();
    assert!(!base_items.is_empty());
    assert_eq!(
        text_at(&base_doc, base_items[0], &["Ingredient"]).as_deref(),
        Some("1010017")
    );
    assert!(!has_descendant_named(&base_doc, "BaseAssetGUID"));

    // Fixed derived asset written to the top level by -f.
    let fixed_path = out.join(derived_name);
    let fixed_text = fs::read_to_string(&fixed_path).unwrap();
    assert!(
        fixed_text.starts_with("<ModOps>\r\n  <ModOp GUID=\"101260\" Type=\"Replace\" Path=\"/\">")
    );
    assert!(fixed_text.contains("<!-- Produces goods. -->"));
    assert!(!fixed_text.contains("VectorElement"));
    let fixed_doc = parse_path(&fixed_path);
    assert_eq!(modop_guid(&fixed_doc), "101260");
    let (_, fixed_values) = asset_values(&fixed_doc);
    assert_eq!(
        text_at(&fixed_doc, fixed_values, &["Standard", "GUID"]).as_deref(),
        Some("101260")
    );
    assert_eq!(
        text_at(&fixed_doc, fixed_values, &["Standard", "Name"]).as_deref(),
        Some("agriculture_colony01_06 (Timber Yard)")
    );
    // Derived values override the base while the base template is retained.
    assert_eq!(
        text_at(&fixed_doc, fixed_values, &["Building", "AssociatedRegions"]).as_deref(),
        Some("Colony01")
    );
    assert_eq!(
        text_at(&fixed_doc, fixed_values, &["FactoryBase", "IsMainFactory"]).as_deref(),
        Some("0")
    );
    assert_eq!(
        text_at(&fixed_doc, fixed_values, &["Building", "BuildingType"]).as_deref(),
        Some("Factory")
    );
    assert_eq!(
        text_at(&fixed_doc, fixed_values, &["Standard", "Version"]).as_deref(),
        Some("main")
    );
    // FixFile never copies BaseAssetGUID.
    assert!(!has_descendant_named(&fixed_doc, "BaseAssetGUID"));
    let fixed_item = at(&fixed_doc, fixed_values, &["Cost", "Costs", "Item"]).unwrap();
    assert_eq!(
        text_at(&fixed_doc, fixed_item, &["Ingredient"]).as_deref(),
        Some("1010017")
    );

    // BaseAssetGUID/ keeps the raw, pre-fix, pre-format extraction.
    let raw_path = out.join("BaseAssetGUID").join(derived_name);
    let raw_text = fs::read_to_string(&raw_path).unwrap();
    assert!(
        raw_text.starts_with("<ModOps>\r\n  <ModOp GUID=\"101260\" Type=\"Replace\" Path=\"/\">")
    );
    assert!(!raw_text.contains("<!--"));
    let raw_doc = parse_path(&raw_path);
    let raw_root = raw_doc.root_element().unwrap();
    let raw_modop = raw_doc.child(raw_root, "ModOp").unwrap();
    let raw_asset = raw_doc.child(raw_modop, "Asset").unwrap();
    assert_eq!(
        text_at(&raw_doc, raw_asset, &["BaseAssetGUID"]).as_deref(),
        Some("1010266")
    );
    assert!(at(&raw_doc, raw_asset, &["Template"]).is_none());
    assert_eq!(
        text_at(&raw_doc, raw_asset, &["Values", "Standard", "GUID"]).as_deref(),
        Some("101260")
    );

    // The real assets.xml keeps its 96,102 definitions and default selection
    // even after being used as extraction source.
    assert_eq!(selection.assets_scanned, 96_102);
}

// ---------------------------------------------------------------------------
// Compile-time guard: keep the test's default template list in sync with the
// bundled resource and the fixlist count.
// ---------------------------------------------------------------------------

#[test]
fn shipped_constant_sizes_are_stable() {
    assert_eq!(FIXLIST.len(), 67);
    assert_eq!(TEMPLATES_USED.len(), 131);
    assert_eq!(BUNDLED_USED_TEMPLATES.lines().count(), 139);
    let _ = TemplateList::Lines(vec!["Guildhouse".to_owned()]);
}
