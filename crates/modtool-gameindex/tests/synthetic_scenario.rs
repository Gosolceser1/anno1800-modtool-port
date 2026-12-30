//! Synthetic scenario-overlay semantics: start-rule precedence, in-place vs
//! renamed ScenarioBaseAssetGUID, DeletedBaseAssetGUID, BaseAssetGUID copies,
//! InheritedIndex, layer precedence and snapshots, plus effective values.

use modtool_core::asset_xml::Document;
use modtool_gameindex::{
    AssetDatabase, LayerId, ScenarioLayer, StartRule, TemplateCatalog, build_catalog,
    resolve_building_category, resolve_effective_text,
};

const TEMPLATES: &str = r#"<Templates>
  <Group><Name>Boxes</Name>
    <Template><Name>Box</Name><Properties>
      <Standard><Version>main</Version></Standard>
      <Building><BuildingCategoryName>7</BuildingCategoryName></Building>
      <Text><LocaText /><TextOverride>0</TextOverride></Text>
      <Object><Variations><Item><Filename>template.cfg</Filename></Item></Variations></Object>
      <Cost><Costs><Item><Ingredient>9</Ingredient><Amount>1</Amount></Item></Costs></Cost>
      <Box>
        <Colour>Blue</Colour><Size>1</Size><Tag>Template</Tag>
        <Nested><A>5</A></Nested>
        <Items><Item><X>7</X></Item></Items>
      </Box>
    </Properties></Template>
    <Template><Name>Other</Name><Properties><Box><Colour>Yellow</Colour></Box></Properties></Template>
  </Group>
</Templates>"#;

const PROPERTIES: &str = r#"<Properties><Groups><Group><Name>Default</Name>
  <DefaultValues>
    <Standard><Version>main</Version><InfoDescription>0</InfoDescription></Standard>
    <Text><LocaText /><Localize>1</Localize><TextOverride>0</TextOverride></Text>
    <Building><BuildingCategoryName>0</BuildingCategoryName><BuildingType>Other</BuildingType></Building>
    <Object><Variations /></Object>
    <Cost><Costs><Item><Ingredient>1</Ingredient></Item></Costs><ItemsPerCost>1</ItemsPerCost></Cost>
    <Box>
      <Colour>Default</Colour><Size>0</Size><Tag>default</Tag>
      <Nested><A>99</A></Nested>
      <Items><Item><X>0</X></Item></Items>
    </Box>
  </DefaultValues>
  <DefaultContainerValues>
    <Box>
      <Nested><B>4</B></Nested>
      <Items><X>0</X></Items>
    </Box>
    <Cost><Costs><Ingredient>0</Ingredient></Costs></Cost>
    <Building><InfluencedByNeighbors><Building>0</Building></InfluencedByNeighbors></Building>
  </DefaultContainerValues>
</Group></Groups></Properties>"#;

const MAIN: &str = r#"<AssetList><Groups><Group><Assets>
  <Asset><Template>Box</Template><Values>
    <Standard><GUID>100</GUID><Name>Main Box</Name></Standard>
    <Building><BuildingCategoryName>7</BuildingCategoryName></Building>
    <Text><TextOverride>0</TextOverride></Text>
    <Object><Variations><Item><Filename>a.cfg</Filename></Item><Item><Filename>b.cfg</Filename></Item></Variations></Object>
    <Cost><Costs><Item><Ingredient>1</Ingredient><Amount>10</Amount></Item></Costs></Cost>
    <Box>
      <Colour>Red</Colour><Size>2</Size><Tag>Old</Tag>
      <Nested><A>1</A></Nested>
      <Items><Item><X>1</X></Item><Item><X>2</X></Item></Items>
    </Box>
  </Values></Asset>
  <Asset><BaseAssetGUID>100</BaseAssetGUID><Values>
    <Standard><GUID>101</GUID><Name>Derived</Name></Standard>
    <Text><TextOverride>77</TextOverride></Text>
    <Building><AssociatedRegions>R1</AssociatedRegions></Building>
    <Box><Colour>Green</Colour></Box>
  </Values></Asset>
  <Asset><Template>Box</Template><Values>
    <Standard><GUID>102</GUID><Name>Third</Name></Standard>
  </Values></Asset>
</Assets></Group></Groups></AssetList>"#;

const SCENARIO: &str = r#"<AssetList><Groups><Group><Assets>
  <Asset><ScenarioBaseAssetGUID>100</ScenarioBaseAssetGUID><Values>
    <Standard><IconFilename>icon.png</IconFilename></Standard>
    <Building><AssociatedRegions>R2</AssociatedRegions></Building>
    <Text><TextOverride>200</TextOverride></Text>
    <Object><Variations /></Object>
    <Box>
      <Colour>Blue</Colour>
      <Size />
      <Tag />
      <Items>
        <Item><VectorElement><InheritedIndex>1</InheritedIndex></VectorElement><X>9</X></Item>
        <Item><VectorElement><InheritedIndex>99</InheritedIndex></VectorElement></Item>
        <Item><X>5</X></Item>
      </Items>
    </Box>
  </Values></Asset>
  <Asset><ScenarioBaseAssetGUID>101</ScenarioBaseAssetGUID><Values>
    <Standard><GUID>201</GUID><Name>Renamed</Name></Standard>
    <Box><Tag>Renamed</Tag></Box>
  </Values></Asset>
  <Asset><DeletedBaseAssetGUID>102</DeletedBaseAssetGUID><Values>
    <Text><TextOverride>999</TextOverride></Text>
  </Values></Asset>
  <Asset><Template>Other</Template><Values>
    <Standard><GUID>300</GUID><Name>New</Name></Standard>
    <Text><TextOverride>300</TextOverride></Text>
  </Values></Asset>
  <Asset><BaseAssetGUID>100</BaseAssetGUID><Values>
    <Standard><GUID>103</GUID><Name>Copy</Name></Standard>
  </Values></Asset>
  <Asset><ScenarioBaseAssetGUID>999</ScenarioBaseAssetGUID><Values><Standard /></Values></Asset>
  <Asset><DeletedBaseAssetGUID>888</DeletedBaseAssetGUID><Values /></Asset>
  <Asset><Template>Other</Template><BaseAssetGUID>100</BaseAssetGUID><Values>
    <Standard><GUID>400</GUID><Name>Template wins</Name></Standard>
  </Values></Asset>
</Assets></Group></Groups></AssetList>"#;

const SECOND: &str = r#"<AssetList><Groups><Group><Assets>
  <Asset><ScenarioBaseAssetGUID>100</ScenarioBaseAssetGUID><Values>
    <Box><Colour>Orange</Colour></Box>
    <Text><TextOverride>77</TextOverride></Text>
  </Values></Asset>
  <Asset><ScenarioBaseAssetGUID>103</ScenarioBaseAssetGUID><Values>
    <Box><Colour>Purple</Colour></Box>
  </Values></Asset>
</Assets></Group></Groups></AssetList>"#;

const TEXTS: &str = r#"<TextExport><Texts>
  <Text><GUID>100</GUID><Text>Main Box Text</Text></Text>
  <Text><GUID>101</GUID><Text>Derived Text</Text></Text>
  <Text><GUID>102</GUID><Text>Third Text</Text></Text>
  <Text><GUID>77</GUID><Text>Override Text</Text></Text>
  <Text><GUID>200</GUID><Text>Scenario Text</Text></Text>
  <Text><GUID>201</GUID><Text>Renamed Text</Text></Text>
  <Text><GUID>300</GUID><Text>New Scenario Text</Text></Text>
  <Text><GUID>7</GUID><Text>Category Seven</Text></Text>
</Texts></TextExport>"#;

fn database() -> AssetDatabase {
    let main = Document::parse(MAIN).unwrap();
    let templates = Document::parse(TEMPLATES).unwrap();
    let properties = Document::parse(PROPERTIES).unwrap();
    AssetDatabase::from_documents(main, &templates, &properties).unwrap()
}

#[test]
fn main_only_catalog_and_effective_values() {
    let db = database();
    let catalog = db.catalog();
    assert_eq!(catalog.len(), 3);
    let stats = catalog.stats();
    assert_eq!(stats.main.records, 3);
    assert_eq!(stats.main.template_assets, 2);
    assert_eq!(stats.main.base_assets, 1);
    assert_eq!(stats.main.assets_added, 3);
    assert_eq!(stats.main.assets_removed, 0);
    assert_eq!(stats.main.assets_after, 3);
    assert_eq!(stats.duplicate_main_guids, 0);
    assert_eq!(stats.main_assets, 3);
    assert_eq!(stats.final_assets, 3);
    // GUID ordering in the BTreeMap.
    let guids: Vec<&str> = catalog.assets().map(|a| a.guid.as_str()).collect();
    assert_eq!(guids, vec!["100", "101", "102"]);

    let base = catalog.asset("100").unwrap();
    assert_eq!(base.template, "Box");
    assert_eq!(base.own_template.as_deref(), Some("Box"));
    assert_eq!(base.base_guid, None);
    assert_eq!(base.root_guid.as_deref(), Some("100"));
    assert_eq!(base.start_rule, StartRule::Template);
    assert_eq!(base.layer, LayerId::Main);
    assert_eq!(base.name.as_deref(), Some("Main Box"));
    assert_eq!(base.text_override, None);
    assert_eq!(base.building_category_name, Some(7));

    let derived = catalog.asset("101").unwrap();
    assert_eq!(derived.template, "Box");
    assert_eq!(derived.own_template, None);
    assert_eq!(derived.base_guid.as_deref(), Some("100"));
    assert_eq!(derived.root_guid.as_deref(), Some("100"));
    assert_eq!(derived.start_rule, StartRule::BaseAsset);
    assert_eq!(derived.text_override, Some(77));
    assert_eq!(
        derived.building_category_name,
        Some(7),
        "inherited from base"
    );
    assert_eq!(derived.name.as_deref(), Some("Derived"));

    // 100: own Values over template values over properties defaults.
    let eff = db.effective_values("100").unwrap().unwrap();
    assert_eq!(eff.effective_template, "Box");
    assert_eq!(eff.value(&["Building", "BuildingCategoryName"]), Some("7"));
    assert_eq!(eff.value(&["Building", "BuildingType"]), Some("Other"));
    assert_eq!(eff.value(&["Box", "Colour"]), Some("Red"));
    assert_eq!(eff.value(&["Box", "Size"]), Some("2"));
    assert_eq!(eff.value(&["Box", "Tag"]), Some("Old"));
    // A nested non-empty struct gets the DCV default B in addition to A.
    assert_eq!(eff.value(&["Box", "Nested", "A"]), Some("1"));
    assert_eq!(eff.value(&["Box", "Nested", "B"]), Some("4"));
    let items = eff.items(&["Box", "Items"]);
    assert_eq!(items.len(), 2);
    assert_eq!(items[0].child_text("X"), Some("1"));
    assert_eq!(items[1].child_text("X"), Some("2"));
    // Own list replaces the template list; item without index starts from the
    // DCV default item (Ingredient 0) and then takes its own fields.
    let costs = eff.items(&["Cost", "Costs"]);
    assert_eq!(costs.len(), 1);
    assert_eq!(costs[0].child_text("Ingredient"), Some("1"));
    assert_eq!(costs[0].child_text("Amount"), Some("10"));
    // Own Object/Variations list replaces the template list.
    let variations: Vec<&str> = eff
        .items(&["Object", "Variations"])
        .iter()
        .filter_map(|item| item.child_text("Filename"))
        .collect();
    assert_eq!(variations, vec!["a.cfg", "b.cfg"]);
    assert_eq!(eff.text_override(), None);
    assert_eq!(eff.text_id(), Some(100));

    // 101: base copy keeps 100's values and overlays its own.
    let eff = db.effective_values("101").unwrap().unwrap();
    assert_eq!(eff.value(&["Box", "Colour"]), Some("Green"));
    assert_eq!(eff.value(&["Box", "Size"]), Some("2"));
    assert_eq!(eff.value(&["Box", "Tag"]), Some("Old"));
    assert_eq!(eff.value(&["Box", "Nested", "B"]), Some("4"));
    assert_eq!(eff.value(&["Building", "AssociatedRegions"]), Some("R1"));
    assert_eq!(eff.value(&["Building", "BuildingCategoryName"]), Some("7"));
    assert_eq!(eff.items(&["Object", "Variations"]).len(), 2);
    assert_eq!(eff.value(&["Cost", "ItemsPerCost"]), Some("1"));
    assert_eq!(eff.text_override(), Some(77));
    assert_eq!(eff.text_id(), Some(77));
}

#[test]
fn scenario_start_rules_counts_and_effective_values() {
    let mut db = database();
    db.add_scenario_bytes("scenario", SCENARIO.as_bytes())
        .unwrap();
    let catalog = db.catalog();
    assert_eq!(catalog.len(), 5);
    let stats = catalog.stats();
    let layer = &stats.layers[0];
    assert_eq!(layer.name, "scenario");
    assert_eq!(layer.records, 8);
    assert_eq!(layer.template_assets, 2);
    assert_eq!(layer.base_assets, 1);
    assert_eq!(layer.scenario_base_in_place, 1);
    assert_eq!(layer.scenario_base_renamed, 1);
    assert_eq!(layer.deleted_bases, 1);
    assert_eq!(layer.dropped_missing_base, 2);
    assert_eq!(layer.dropped_missing_base_guids, vec!["999", "888"]);
    assert_eq!(layer.dropped_no_guid, 0);
    assert_eq!(layer.no_start_rule, 0);
    assert_eq!(layer.unresolved_templates, 0);
    assert_eq!(layer.assets_added, 4);
    assert_eq!(layer.assets_removed, 2);
    assert_eq!(layer.replaced_existing, 0);
    assert_eq!(layer.assets_after, 5);
    assert_eq!(layer.added_guids, vec!["201", "300", "103", "400"]);
    assert_eq!(layer.removed_guids, vec!["101", "102"]);
    assert_eq!(stats.final_assets, 5);

    let guids: Vec<&str> = catalog.assets().map(|a| a.guid.as_str()).collect();
    assert_eq!(guids, vec!["100", "103", "201", "300", "400"]);
    assert!(catalog.asset("101").is_none());
    assert!(catalog.asset("102").is_none());

    // --- 100: in-place ScenarioBaseAssetGUID --------------------------------
    let asset = catalog.asset("100").unwrap();
    assert_eq!(asset.layer, LayerId::Scenario("scenario".into()));
    assert_eq!(asset.start_rule, StartRule::ScenarioBase);
    assert_eq!(asset.base_guid.as_deref(), Some("100"));
    assert_eq!(asset.root_guid.as_deref(), Some("100"));
    assert_eq!(asset.template, "Box");
    assert_eq!(asset.own_template, None);
    assert_eq!(asset.name.as_deref(), Some("Main Box"));
    assert_eq!(asset.text_override, Some(200));
    assert_eq!(asset.building_category_name, Some(7));

    let eff = db.effective_values("100").unwrap().unwrap();
    assert_eq!(eff.layer, LayerId::Scenario("scenario".into()));
    assert_eq!(eff.value(&["Box", "Colour"]), Some("Blue"));
    // Empty number keeps inherited value.
    assert_eq!(eff.value(&["Box", "Size"]), Some("2"));
    // Empty text becomes empty.
    assert_eq!(eff.value(&["Box", "Tag"]), Some(""));
    // Absent struct keeps inherited nested fields.
    assert_eq!(eff.value(&["Box", "Nested", "A"]), Some("1"));
    assert_eq!(eff.value(&["Box", "Nested", "B"]), Some("4"));
    // List replaced; InheritedIndex 1 -> X2 then own X9; 99 and no index -> default X0.
    let items = eff.items(&["Box", "Items"]);
    assert_eq!(items.len(), 3);
    assert_eq!(items[0].child_text("X"), Some("9"));
    assert_eq!(items[1].child_text("X"), Some("0"));
    assert_eq!(items[2].child_text("X"), Some("5"));
    assert!(items[2].element("VectorElement").is_none());
    // Empty Variations list clears the inherited list.
    assert_eq!(eff.items(&["Object", "Variations"]).len(), 0);
    // The overlay does not touch Cost; base list and defaults stay.
    assert_eq!(eff.items(&["Cost", "Costs"]).len(), 1);
    assert_eq!(
        eff.value(&["Cost", "Costs", "Item", "Ingredient"]),
        Some("1")
    );
    // Standard struct inherits GUID/Name and takes the new icon.
    assert_eq!(eff.value(&["Standard", "GUID"]), Some("100"));
    assert_eq!(eff.value(&["Standard", "Name"]), Some("Main Box"));
    assert_eq!(eff.value(&["Standard", "IconFilename"]), Some("icon.png"));
    assert_eq!(eff.value(&["Building", "AssociatedRegions"]), Some("R2"));
    assert_eq!(eff.value(&["Building", "BuildingCategoryName"]), Some("7"));
    assert_eq!(eff.text_override(), Some(200));

    // --- 201: renamed ScenarioBaseAssetGUID (base 101 removed) --------------
    let asset = catalog.asset("201").unwrap();
    assert_eq!(asset.layer, LayerId::Scenario("scenario".into()));
    assert_eq!(asset.start_rule, StartRule::ScenarioBase);
    assert_eq!(asset.base_guid.as_deref(), Some("101"));
    assert_eq!(asset.root_guid.as_deref(), Some("100"));
    assert_eq!(asset.template, "Box");
    assert_eq!(asset.own_template, None);
    assert_eq!(asset.name.as_deref(), Some("Renamed"));
    assert_eq!(
        asset.text_override,
        Some(77),
        "override inherited from base 101"
    );
    assert_eq!(asset.building_category_name, Some(7));
    let eff = db.effective_values("201").unwrap().unwrap();
    assert_eq!(eff.value(&["Box", "Colour"]), Some("Green"));
    assert_eq!(eff.value(&["Box", "Tag"]), Some("Renamed"));
    assert_eq!(eff.value(&["Text", "TextOverride"]), Some("77"));
    assert_eq!(eff.value(&["Standard", "GUID"]), Some("201"));
    assert_eq!(eff.text_id(), Some(77));

    // --- 103: BaseAssetGUID created after the in-place overlay of 100 -------
    let asset = catalog.asset("103").unwrap();
    assert_eq!(asset.start_rule, StartRule::BaseAsset);
    assert_eq!(asset.base_guid.as_deref(), Some("100"));
    assert_eq!(asset.root_guid.as_deref(), Some("100"));
    assert_eq!(asset.layer, LayerId::Scenario("scenario".into()));
    assert_eq!(asset.name.as_deref(), Some("Copy"));
    assert_eq!(
        asset.text_override,
        Some(200),
        "copy snapshots 100's overlay"
    );
    let eff = db.effective_values("103").unwrap().unwrap();
    assert_eq!(eff.value(&["Box", "Colour"]), Some("Blue"));
    assert_eq!(eff.value(&["Box", "Tag"]), Some(""));
    assert_eq!(eff.items(&["Object", "Variations"]).len(), 0);
    assert_eq!(eff.value(&["Box", "Items", "Item", "X"]), Some("9"));

    // --- 300: Template asset new in the scenario (Other template) -----------
    let asset = catalog.asset("300").unwrap();
    assert_eq!(asset.start_rule, StartRule::Template);
    assert_eq!(asset.template, "Other");
    assert_eq!(asset.own_template.as_deref(), Some("Other"));
    assert_eq!(asset.base_guid, None);
    assert_eq!(asset.root_guid, None);
    assert_eq!(asset.text_override, Some(300));
    assert_eq!(asset.building_category_name, None);
    let eff = db.effective_values("300").unwrap().unwrap();
    assert_eq!(eff.value(&["Box", "Colour"]), Some("Yellow"));
    // DefaultValues/Box supplies the rest; Nested is non-empty so DCV adds B.
    assert_eq!(eff.value(&["Box", "Size"]), Some("0"));
    assert_eq!(eff.value(&["Box", "Tag"]), Some("default"));
    assert_eq!(eff.value(&["Box", "Nested", "A"]), Some("99"));
    assert_eq!(eff.value(&["Box", "Nested", "B"]), Some("4"));
    assert_eq!(eff.text_override(), Some(300));

    // --- 400: Template wins over BaseAssetGUID ------------------------------
    let asset = catalog.asset("400").unwrap();
    assert_eq!(asset.start_rule, StartRule::Template);
    assert_eq!(asset.template, "Other");
    assert_eq!(asset.base_guid, None);
    assert_eq!(asset.own_template.as_deref(), Some("Other"));
    let eff = db.effective_values("400").unwrap().unwrap();
    assert_eq!(eff.value(&["Box", "Colour"]), Some("Yellow"));
    assert_eq!(eff.value(&["Box", "Tag"]), Some("default"));
    assert_eq!(eff.text_override(), None);
    assert_eq!(eff.text_id(), Some(400));

    // --- Text/category resolution -------------------------------------------
    let texts = modtool_gameindex::TextCatalog::parse(TEXTS.as_bytes()).unwrap();
    let r = db.text_resolution("100", &texts).unwrap();
    assert_eq!(r.text_id, Some(200));
    assert_eq!(r.localized.as_deref(), Some("Scenario Text"));
    assert_eq!(r.display_name.as_deref(), Some("Scenario Text"));
    let r = db.text_resolution("201", &texts).unwrap();
    assert_eq!(r.text_id, Some(77));
    assert_eq!(r.localized.as_deref(), Some("Override Text"));
    let r = db.text_resolution("300", &texts).unwrap();
    assert_eq!(r.localized.as_deref(), Some("New Scenario Text"));
    let r = db.text_resolution("400", &texts).unwrap();
    assert_eq!(r.text_id, Some(400));
    assert!(r.text_missing);
    assert_eq!(r.localized, None);
    assert_eq!(r.display_name.as_deref(), Some("Template wins"));
    let category = resolve_building_category(catalog.asset("100").unwrap(), &texts).unwrap();
    assert_eq!(category.id, 7);
    assert_eq!(category.label.as_deref(), Some("Category Seven"));
    let r = resolve_effective_text(&eff, None, &texts);
    assert_eq!(r.maker_name.as_deref(), Some("Template wins"));
}

#[test]
fn later_layers_win_but_copies_snapshot_the_layer_they_are_made_in() {
    let mut db = database();
    db.add_scenario_bytes("scenario", SCENARIO.as_bytes())
        .unwrap();
    db.add_scenario_bytes("second", SECOND.as_bytes()).unwrap();
    let stats = db.catalog().stats();
    let second = &stats.layers[1];
    assert_eq!(second.name, "second");
    assert_eq!(second.records, 2);
    assert_eq!(second.scenario_base_in_place, 2);
    assert_eq!(second.assets_added, 0);
    assert_eq!(second.assets_removed, 0);
    assert_eq!(second.assets_after, 5);

    let asset = db.catalog().asset("100").unwrap();
    assert_eq!(asset.layer, LayerId::Scenario("second".into()));
    assert_eq!(asset.text_override, Some(77));
    let eff = db.effective_values("100").unwrap().unwrap();
    assert_eq!(eff.value(&["Box", "Colour"]), Some("Orange"));
    assert_eq!(
        eff.value(&["Box", "Tag"]),
        Some(""),
        "layer 1's clear is kept"
    );
    assert_eq!(eff.items(&["Box", "Items"]).len(), 3);
    assert_eq!(eff.text_id(), Some(77));

    // 103 was created in layer 1 from 100 as it was then; modifying 100 again
    // in layer 2 must not change 103's other fields.
    let asset = db.catalog().asset("103").unwrap();
    assert_eq!(asset.layer, LayerId::Scenario("second".into()));
    assert_eq!(asset.text_override, Some(200), "snapshot from layer 1");
    let eff = db.effective_values("103").unwrap().unwrap();
    assert_eq!(eff.value(&["Box", "Colour"]), Some("Purple"));
    assert_eq!(eff.value(&["Box", "Tag"]), Some(""));
    assert_eq!(eff.items(&["Box", "Items"]).len(), 3);
    assert_eq!(eff.items(&["Object", "Variations"]).len(), 0);
    assert_eq!(eff.text_override(), Some(200));

    // Clearing the layers restores the main-only catalog exactly.
    db.clear_scenarios();
    assert_eq!(db.catalog().len(), 3);
    assert!(db.catalog().stats().layers.is_empty());
    assert!(db.catalog().asset("201").is_none());
    assert!(db.catalog().asset("101").is_some());
    assert_eq!(
        db.effective_values("101")
            .unwrap()
            .unwrap()
            .value(&["Box", "Colour"]),
        Some("Green")
    );
}

#[test]
fn standalone_build_catalog_matches_database_catalog() {
    let main = Document::parse(MAIN).unwrap();
    let scenario = Document::parse(SCENARIO).unwrap();
    let templates = TemplateCatalog::parse(TEMPLATES.as_bytes()).unwrap();
    let catalog = build_catalog(
        &main,
        &templates,
        &[ScenarioLayer::new("scenario", &scenario)],
    );
    assert_eq!(catalog.len(), 5);
    assert_eq!(
        catalog
            .assets()
            .map(|a| a.guid.as_str())
            .collect::<Vec<_>>(),
        vec!["100", "103", "201", "300", "400"]
    );
    let layer = &catalog.stats().layers[0];
    assert_eq!(layer.assets_added, 4);
    assert_eq!(layer.assets_removed, 2);
    assert_eq!(layer.added_guids, vec!["201", "300", "103", "400"]);
    // Adding the second layer by reference works the same way.
    let second = Document::parse(SECOND).unwrap();
    let catalog = build_catalog(
        &main,
        &templates,
        &[
            ScenarioLayer::new("scenario", &scenario),
            ScenarioLayer::new("second", &second),
        ],
    );
    assert_eq!(catalog.len(), 5);
    assert_eq!(catalog.stats().layers[1].assets_after, 5);
}
